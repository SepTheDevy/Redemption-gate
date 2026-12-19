//! The party: members in slots, the current player, the follow flag, stances,
//! experience counters, awards and rank-ups. The advancement screen is in `advance`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use vtm_script::bridge::Guid;

use super::advance::Screen;
use super::cost::stat;
use super::data::PartyData;
use super::host::{EndScreen, Layer, PartyHost};
use super::rank::{self, ActorType};
use crate::ai::Stance;

/// The follow flag: the value 4096 of the second actor flag word.
pub const FOLLOW_FLAG: i32 = 0x1000;
/// Party slots (natives_misc §3.1).
pub const MAX_MEMBERS: usize = 4;
/// Each experience counter is limited to 0..100,000,000 after an award (natives_misc §3.2).
pub const XP_LIMIT: i64 = 100_000_000;
/// The chance of the `vox_newplayer` bark after TAB.
pub const NEWPLAYER_CHANCE: f64 = 0.2;

/// The UI sound events the party requests (`ui.nag`; §2.4, §2.5, §4.2).
pub mod ui_event {
    pub const NEWRANK: &str = "NEWRANK";
    pub const CHARACTERCHANGE: &str = "CHARACTERCHANGE";
    pub const BUTTONDEPRESS: &str = "BUTTONDEPRESS";
}

/// The message line of a rank-up.
pub const RPG_NEWRANKGAINED: &str = "RPG_NEWRANKGAINED";

/// A player's two experience counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experience {
    pub available: i32,
    pub total: i32,
}

impl Experience {
    /// The counters a character file gives (`experience`, `totalexperience`; 0 without the line, npc §4).
    pub fn from_file(experience: Option<i32>, total: Option<i32>) -> Experience {
        Experience {
            available: experience.unwrap_or(0),
            total: total.unwrap_or(0),
        }
    }
}

fn limited(v: i64) -> i32 {
    v.clamp(0, XP_LIMIT) as i32
}

/// The stance buttons and keys.
pub fn stance_bark(s: Stance) -> &'static str {
    match s {
        Stance::Attack => "vox_attackmode",
        Stance::Neutral => "vox_neutral",
        Stance::Defend => "vox_defendmode",
    }
}

#[derive(Default)]
pub(super) struct State {
    /// Members in slot order.
    pub slots: Vec<Guid>,
    pub current: Guid,
    /// The stance of each slot; it belongs to the slot.
    pub stances: [Stance; MAX_MEMBERS],
    pub xp: HashMap<Guid, Experience>,
    /// The open advancement screen.
    pub screen: Option<Screen>,
    /// The HUD was built (a level start) and the advancement screen has not opened since.
    pub hud_fresh: bool,
    /// The discipline pane's tabs and scrolling.
    pub pane: super::discpane::PaneState,
    /// Rev 8 §5.2 "Tab press": per player character its current tab and the tab row's scroll (tab, first tab),
    /// restored when the pane shows that character again.
    pub pane_tabs: HashMap<Guid, (usize, usize)>,
}

/// The party system of a running game.
pub struct PartySystem<H> {
    pub host: H,
    pub data: Rc<PartyData>,
    pub(super) st: RefCell<State>,
}

impl<H: PartyHost> PartySystem<H> {
    pub fn new(host: H, data: Rc<PartyData>) -> PartySystem<H> {
        PartySystem {
            host,
            data,
            st: RefCell::new(State::default()),
        }
    }

    // ---- membership

    /// The members in slot order.
    pub fn members(&self) -> Vec<Guid> {
        self.st.borrow().slots.clone()
    }

    /// The member in a slot, 0 for an empty slot.
    pub fn member(&self, slot: usize) -> Guid {
        self.st.borrow().slots.get(slot).copied().unwrap_or(0)
    }

    pub fn slot_of(&self, p: Guid) -> Option<usize> {
        self.st.borrow().slots.iter().position(|&m| m == p)
    }

    pub fn is_member(&self, p: Guid) -> bool {
        p != 0 && self.slot_of(p).is_some()
    }

    /// The current player, 0 when there is none.
    pub fn current(&self) -> Guid {
        self.st.borrow().current
    }

    /// The starting character: when the party has no member, `p` becomes the only member and the current
    /// player and gets the follow flag. False (nothing done) while the party already has a member.
    pub fn start_character(&self, p: Guid) -> bool {
        {
            let mut st = self.st.borrow_mut();
            if !st.slots.is_empty() {
                return false;
            }
            st.slots.push(p);
            st.current = p;
        }
        self.host.set_party_flag(p, true);
        self.host.set_flags2(p, self.host.flags2(p) | FOLLOW_FLAG);
        self.host.portraits_changed();
        self.host.current_changed(p);
        true
    }

    /// `AddToParty` (natives_misc §3.1, §2.2): false when the party is full or `p` is a member; otherwise `p` joins
    /// the first free slot, gets `THING_AF_PARTY` and the follow flag, the portraits are refreshed and the party AI
    /// learns of it.
    pub fn join(&self, p: Guid) -> bool {
        {
            let mut st = self.st.borrow_mut();
            if p == 0 || st.slots.len() >= MAX_MEMBERS || st.slots.contains(&p) {
                return false;
            }
            st.slots.push(p);
        }
        self.host.set_party_flag(p, true);
        self.host.set_flags2(p, self.host.flags2(p) | FOLLOW_FLAG);
        self.host.portraits_changed();
        self.host.member_joined(p);
        true
    }

    /// `RemoveFromParty` (natives_misc §3.1, §2.3): false for a non-member; otherwise the later members move up,
    /// `THING_AF_PARTY` is cleared (the follow flag is not) and, when it was the current player, the first remaining
    /// member without `THING_AF_DEAD` becomes current; when every remaining member is dead the party-dead end screen
    /// is requested and the first remaining member becomes current; with no member left there is none.
    pub fn leave(&self, p: Guid) -> bool {
        let (was_current, rest) = {
            let mut st = self.st.borrow_mut();
            let Some(i) = st.slots.iter().position(|&m| m == p) else {
                return false;
            };
            st.slots.remove(i);
            (st.current == p, st.slots.clone())
        };
        self.host.set_party_flag(p, false);
        if was_current {
            let next = rest.iter().copied().find(|&m| !self.host.is_dead(m));
            let next = match next {
                Some(m) => m,
                None if !rest.is_empty() => {
                    self.host.end_screen(EndScreen::PartyDead);
                    rest[0]
                }
                None => 0,
            };
            self.st.borrow_mut().current = next;
            if next != 0 {
                self.host.current_changed(next);
            }
        }
        self.host.portraits_changed();
        true
    }

    /// `SetCurrentPlayer` (natives_misc §3.1): true at once for the current player; false for a non-member;
    /// otherwise the member becomes current.
    pub fn set_current(&self, p: Guid) -> bool {
        if p != 0 && p == self.current() {
            return true;
        }
        if !self.is_member(p) {
            return false;
        }
        self.st.borrow_mut().current = p;
        self.host.current_changed(p);
        true
    }

    /// TAB: the sound `CHARACTERCHANGE`, then the next member after the current one (wrapping, dead members
    /// included) becomes current; rev 9: when it is not moving, can act now and can bark, one number u is drawn and it
    /// barks `vox_newplayer` when u < 0.2; otherwise no number is drawn.
    pub fn key_tab(&self) {
        self.host.ui_sound(ui_event::CHARACTERCHANGE);
        let (slots, cur) = {
            let st = self.st.borrow();
            (st.slots.clone(), st.current)
        };
        if slots.len() < 2 {
            return;
        }
        let i = slots.iter().position(|&m| m == cur).map_or(0, |i| i + 1);
        let next = slots[i % slots.len()];
        if next == cur {
            return;
        }
        self.st.borrow_mut().current = next;
        self.host.current_changed(next);
        if !self.host.is_dead(next)
            && self.host.idle(next)
            && self.host.can_bark(next)
            && vtm_platform::draws::tagged(vtm_platform::draws::fam::AI_TAB_BARK, || {
                self.host.chance()
            }) < NEWPLAYER_CHANCE
        {
            self.host.bark(next, "vox_newplayer");
        }
    }

    /// F6, F7 and the keys of slots 2 and 3: the member of the slot becomes current as by `SetCurrentPlayer`;
    /// an empty slot does nothing; no sound.
    pub fn key_slot(&self, slot: usize) {
        let m = self.member(slot);
        if m != 0 {
            self.set_current(m);
        }
    }

    /// The death of a member: when it was the current player, the next member after it in slot order that is
    /// not dead becomes current, else the first one from slot 0 that is not dead; when every member is dead the
    /// party-dead end screen is requested.
    pub fn member_died(&self, p: Guid) {
        let (slots, cur) = {
            let st = self.st.borrow();
            (st.slots.clone(), st.current)
        };
        if p != cur || slots.is_empty() {
            return;
        }
        // §6.3 rev 10: the death of the current player fills the character pane for it (the controlled character);
        // the next member's taking over fills it again.
        self.host.fill_character_pane(p);
        let i = slots.iter().position(|&m| m == p).map_or(0, |i| i + 1);
        let next = slots[i.min(slots.len())..]
            .iter()
            .chain(slots.iter())
            .copied()
            .find(|&m| !self.host.is_dead(m));
        match next {
            Some(m) => {
                self.st.borrow_mut().current = m;
                self.host.current_changed(m);
            }
            None => self.host.end_screen(EndScreen::PartyDead),
        }
    }

    /// Members whose humanity reached 0: the humanity end screen naming them is requested (marking every
    /// member dead is the engine's part of that screen).
    pub fn humanity_lost(&self, at_zero: &[Guid]) {
        self.host
            .end_screen(EndScreen::HumanityLost(at_zero.to_vec()));
    }

    /// Every member leaves (main menu, new game; §2.3): slots, current player, stances, counters and the screen are
    /// forgotten.
    pub fn clear(&self) {
        let members = self.members();
        *self.st.borrow_mut() = State::default();
        for m in members {
            self.host.set_party_flag(m, false);
        }
    }

    // ---- follow flag

    /// Whether `p` follows the current player: a member with the follow flag.
    pub fn follows(&self, p: Guid) -> bool {
        self.is_member(p) && self.host.flags2(p) & FOLLOW_FLAG != 0
    }

    /// The members that follow (Ctrl+click walk order, §2.5).
    pub fn followers(&self) -> Vec<Guid> {
        self.members()
            .into_iter()
            .filter(|&m| self.host.flags2(m) & FOLLOW_FLAG != 0)
            .collect()
    }

    /// Toggles a member's follow flag (key G, check box `statusParty<slot>`): a living member barks
    /// `vox_startfollow` (set) or `vox_stopfollow` (cleared).
    pub fn toggle_follow(&self, p: Guid) {
        if p == 0 {
            return;
        }
        let w = self.host.flags2(p) ^ FOLLOW_FLAG;
        self.host.set_flags2(p, w);
        if !self.host.is_dead(p) {
            self.host.bark(
                p,
                if w & FOLLOW_FLAG != 0 {
                    "vox_startfollow"
                } else {
                    "vox_stopfollow"
                },
            );
        }
        self.host.portraits_changed();
    }

    /// Key G: `BUTTONDEPRESS`, then the current player's follow flag toggles.
    pub fn key_follow(&self) {
        self.host.ui_sound(ui_event::BUTTONDEPRESS);
        let cur = self.current();
        if self.is_member(cur) {
            self.toggle_follow(cur);
        }
    }

    /// The check box `statusParty<slot>`.
    pub fn follow_box(&self, slot: usize) {
        let m = self.member(slot);
        if m != 0 {
            self.toggle_follow(m);
        }
    }

    /// A click on the status-bar button `sbRegroupButton`: the right click acts as the left click with
    /// a Shift key (left or right, rev 5) held: the follow flag is cleared on every member.
    pub fn regroup_click(&self, right: bool, shift: bool) {
        self.regroup(right || shift);
    }

    /// The gameplay key R: it presses and releases the regroup button, the same as its left click
    /// (Shift + R clears), and requests `BUTTONDEPRESS`. The caller routes it only when the key presses reach the
    /// gameplay keys and the status bar exists.
    pub fn key_regroup(&self, shift: bool) {
        self.host.ui_sound(ui_event::BUTTONDEPRESS);
        self.regroup_click(false, shift);
    }

    /// The status-bar button `sbRegroupButton`: every member stops its action and walk and loses its AI target;
    /// then the follow flag is set on every member (cleared with a modifier key held or by the right
    /// click, [`Self::regroup_click`]); the living current player barks `vox_regroup` (set) or `vox_stopfollow`
    /// (cleared).
    pub fn regroup(&self, modifier: bool) {
        let members = self.members();
        for &m in &members {
            self.host.stop_member(m);
        }
        for &m in &members {
            let w = self.host.flags2(m);
            self.host.set_flags2(
                m,
                if modifier {
                    w & !FOLLOW_FLAG
                } else {
                    w | FOLLOW_FLAG
                },
            );
        }
        let cur = self.current();
        if cur != 0 && !self.host.is_dead(cur) {
            self.host.bark(
                cur,
                if modifier {
                    "vox_stopfollow"
                } else {
                    "vox_regroup"
                },
            );
        }
        self.host.portraits_changed();
    }

    // ---- stances

    /// The stance of a slot.
    pub fn slot_stance(&self, slot: usize) -> Stance {
        self.st
            .borrow()
            .stances
            .get(slot)
            .copied()
            .unwrap_or_default()
    }

    /// The stance of a member (that of its slot); neutral for a non-member.
    pub fn stance(&self, p: Guid) -> Stance {
        self.slot_of(p)
            .map_or(Stance::Neutral, |i| self.slot_stance(i))
    }

    /// The stances of the four slots (for saving).
    pub fn stances(&self) -> [Stance; MAX_MEMBERS] {
        self.st.borrow().stances
    }

    pub fn set_stances(&self, s: [Stance; MAX_MEMBERS]) {
        self.st.borrow_mut().stances = s;
    }

    /// Keys A, N, E: the stance of every member; no sound, no bark.
    pub fn key_stance(&self, s: Stance) {
        {
            let mut st = self.st.borrow_mut();
            let n = st.slots.len();
            for x in &mut st.stances[..n] {
                *x = s;
            }
        }
        self.host.portraits_changed();
    }

    /// The radio buttons `sbAttackRadio`, `sbNeutralRadio`, `sbDefenseRadio`: the living current player barks
    /// the stance's word, then every member's stance is set (with a modifier key held only the current player's).
    pub fn stance_button(&self, s: Stance, modifier: bool) {
        let cur = self.current();
        if cur != 0 && !self.host.is_dead(cur) {
            self.host.bark(cur, stance_bark(s));
        }
        if modifier {
            if let Some(i) = self.slot_of(cur) {
                self.st.borrow_mut().stances[i] = s;
            }
            self.host.portraits_changed();
        } else {
            self.key_stance(s);
        }
    }

    // ---- experience and ranks

    /// The player's counters (0, 0 for a player the party system has not seen).
    pub fn experience(&self, p: Guid) -> Experience {
        self.st.borrow().xp.get(&p).copied().unwrap_or_default()
    }

    /// Set both counters without a rank-up: a created character (its file's values) or a save-game load.
    pub fn set_experience(&self, p: Guid, e: Experience) {
        self.st.borrow_mut().xp.insert(p, e);
        self.host.refresh_panes(p);
    }

    /// The rank of a player from its total.
    pub fn rank(&self, p: Guid) -> u8 {
        rank::rank_of(
            ActorType::from_value(self.host.actor_type(p)),
            self.experience(p).total,
        )
    }

    /// The string-table key of the player's rank title.
    pub fn title_key(&self, p: Guid) -> Option<&'static str> {
        rank::title_key(ActorType::from_value(self.host.actor_type(p)), self.rank(p))
    }

    /// An award of `xp` to a player: both counters change and are limited to 0..100,000,000; when the
    /// rank of the new total is higher than that of the old one, the reached rank's rank-up follows; the panes are
    /// refreshed.
    pub fn award(&self, p: Guid, xp: i32) {
        let ty = ActorType::from_value(self.host.actor_type(p));
        let (before, after) = {
            let mut st = self.st.borrow_mut();
            let e = st.xp.entry(p).or_default();
            let before = *e;
            e.available = limited(i64::from(e.available) + i64::from(xp));
            e.total = limited(i64::from(e.total) + i64::from(xp));
            (before, *e)
        };
        let (r0, r1) = (
            rank::rank_of(ty, before.total),
            rank::rank_of(ty, after.total),
        );
        if r1 > r0 {
            self.rank_up(p, ty, r1);
        }
        self.host.refresh_panes(p);
    }

    /// The rank-up of reaching `rank`: message line, `NEWRANK`, the pool and health bonuses of that rank only.
    fn rank_up(&self, p: Guid, ty: ActorType, reached: u8) {
        // §6.3 rev 10: a rank-up fills the character pane for the player that ranked up, whether or not it is shown.
        self.host.fill_character_pane(p);
        let name = self.host.name(p);
        self.host.message(RPG_NEWRANKGAINED, &name);
        self.host.ui_sound(ui_event::NEWRANK);
        let Some(b) = rank::bonus(ty, reached) else {
            return;
        };
        let (pool, value) = if ty.uses_mana() {
            (stat::MANAPOOL, stat::MANA)
        } else {
            (stat::BLOODPOOL, stat::BLOOD)
        };
        // §4.2 rev 11: these are base values. The pool's base becomes its current value plus the bonus and its current
        // value is recomputed from the base and the active effects; then the base of blood (a human: mana) becomes the
        // pool's new current value and its current value is recomputed the same way (so a later recomputation from the
        // base, e.g. `ef_increasemanaot`, keeps the full pool; `m6/party_advance2` mana 190 / 190 to `quit`).
        let np = self.host.stat(p, Layer::Current, pool) + b.pool as f32;
        self.host.store_stat(p, Layer::Base, pool, np);
        self.host.recompute_stat(p, pool);
        let nv = self.host.stat(p, Layer::Current, pool);
        self.host.store_stat(p, Layer::Base, value, nv);
        self.host.recompute_stat(p, value);
        let m = self.host.max_health(p) + b.health as f32;
        self.host.store_max_health(p, m);
        self.host.heal(p, b.health as f32);
    }

    /// The game's own party award: the amount as it is to every member that is
    /// not dead, in slot order; 0 awards nothing.
    pub fn award_game(&self, amount: i32) {
        if amount == 0 {
            return;
        }
        for m in self.members() {
            if !self.host.is_dead(m) {
                self.award(m, amount);
            }
        }
    }

    /// The kill award: when the killer counts as a player character (itself, or the owner of the killing
    /// projectile or explosion; it need not be a member), the party award of the dead thing's XP value.
    pub fn kill(&self, xp_value: i32, killer_is_player_character: bool) {
        if killer_is_player_character {
            self.award_game(xp_value);
        }
    }

    /// Console `xp [n]`: the current player, when it is a player, gets n (1000 without an
    /// argument) with the sign kept.
    pub fn console_xp(&self, n: Option<i32>) {
        let cur = self.current();
        if cur != 0 && self.host.is_player(cur) {
            self.award(cur, n.unwrap_or(1000));
        }
    }
}
