//! The advancement screen: who is advanced, the starting state, purchases of stats and
//! discipline levels, the hover texts, reset, OK and closing; and the `SetupAdvance` / `Advance` request of
//! `natives seq` §6.3 ([`AdvanceSetup`]).

use std::collections::VecDeque;

use vtm_script::bridge::Guid;

use super::cost::{self, stat};
use super::host::{DisciplineLevel, Layer, PartyHost};
use super::rank::ActorType;
use super::system::{Experience, PartySystem};

/// The stat "+" buttons of the character pane, with their stats; `advFaith` only for a human.
pub const STAT_BUTTONS: [(&str, i32); 10] = [
    ("advstrength", stat::STRENGTH),
    ("advdexterity", stat::DEXTERITY),
    ("advstamina", stat::STAMINA),
    ("advperception", stat::PERCEPTION),
    ("advintelligence", stat::INTELLIGENCE),
    ("advwits", stat::WITS),
    ("advcharisma", stat::CHARISMA),
    ("advmanipulation", stat::MANIPULATION),
    ("advappearance", stat::APPEARANCE),
    ("advfaith", stat::FAITH),
];

/// String keys of the screen.
pub mod key {
    pub const STATCOST: &str = "UI_ADVANCEMENT_STATCOST";
    pub const DISCCOST: &str = "UI_ADVANCEMENT_DISCCOST";

    /// The `system.nls` key of a stat's display name: `RPG_STAT_<NAME>`, for the stats of the screen.
    pub fn stat_name(s: i32) -> Option<&'static str> {
        use super::stat::*;
        Some(match s {
            STRENGTH => "RPG_STAT_STRENGTH",
            DEXTERITY => "RPG_STAT_DEXTERITY",
            STAMINA => "RPG_STAT_STAMINA",
            PERCEPTION => "RPG_STAT_PERCEPTION",
            INTELLIGENCE => "RPG_STAT_INTELLIGENCE",
            WITS => "RPG_STAT_WITS",
            CHARISMA => "RPG_STAT_CHARISMA",
            MANIPULATION => "RPG_STAT_MANIPULATION",
            APPEARANCE => "RPG_STAT_APPEARANCE",
            FAITH => "RPG_STAT_FAITH",
            _ => return None,
        })
    }
}

/// The colours of a cost line: white when the available experience covers the cost, else red, opaque.
pub const COST_WHITE: [u8; 3] = [255, 255, 255];
pub const COST_RED: [u8; 3] = [255, 0, 0];

/// A control of the advancement screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// `adv<Stat>` of the character pane.
    Stat(i32),
    /// `advDisc<n>` of the discipline pane: visible slot n.
    Discipline(usize),
    /// `ADVresetButton` (or ESCAPE).
    Reset,
    /// `ADVokButton` (or ENTER).
    Ok,
}

impl Control {
    /// The control of a pane element (names compared without regard to ASCII case); `None` for other elements.
    pub fn of_element(element: &str) -> Option<Control> {
        let e = element.to_ascii_lowercase();
        if let Some(&(_, s)) = STAT_BUTTONS.iter().find(|(n, _)| *n == e) {
            return Some(Control::Stat(s));
        }
        if let Some(n) = e.strip_prefix("advdisc") {
            return n
                .parse()
                .ok()
                .filter(|&n: &usize| n < 5)
                .map(Control::Discipline);
        }
        match e.as_str() {
            "advresetbutton" => Some(Control::Reset),
            "advokbutton" => Some(Control::Ok),
            _ => None,
        }
    }
}

/// The state of a player when the screen began to show it: restored by a reset.
#[derive(Clone, Debug, PartialEq)]
pub struct StartState {
    pub experience: Experience,
    pub base: [f32; stat::COUNT],
    pub current: [f32; stat::COUNT],
    pub disciplines: Vec<DisciplineLevel>,
}

/// The open screen.
#[derive(Clone, Debug)]
pub(super) struct Screen {
    pub player: Guid,
    pub start: StartState,
    /// The players still to show after OK, in order.
    pub queue: VecDeque<Guid>,
}

/// What a click or key did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing (no screen, a refused or impossible purchase, an element that is no control).
    Nothing,
    /// A stat or discipline was bought.
    Bought,
    /// The shown player is back at its starting state.
    Reset,
    /// OK: the next player is shown.
    Next(Guid),
    /// OK on the last player: the screen closed.
    Closed,
}

/// A hover text of the description pane: its lines, red when the available experience does not cover the
/// cost, and the colour the cost line is given (rev 5: [`COST_WHITE`] or [`COST_RED`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoverText {
    pub lines: Vec<String>,
    pub red: bool,
    pub colour: [u8; 3],
}

/// Fills `%s` and `%d` of a string-table format in order.
pub fn fill(format: &str, s: &str, d: i32) -> String {
    let mut out = String::new();
    let mut rest = format;
    let (mut used_s, mut used_d) = (false, false);
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if let Some(t) = tail.strip_prefix("%%") {
            out.push('%');
            rest = t;
        } else if let Some(t) = tail.strip_prefix("%s").filter(|_| !used_s) {
            out.push_str(s);
            used_s = true;
            rest = t;
        } else if let Some(t) = tail.strip_prefix("%d").filter(|_| !used_d) {
            out.push_str(&d.to_string());
            used_d = true;
            rest = t;
        } else {
            out.push('%');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

impl<H: PartyHost> PartySystem<H> {
    /// Whether the screen is open: it pauses a single-player game.
    pub fn advancing(&self) -> Option<Guid> {
        self.st.borrow().screen.as_ref().map(|s| s.player)
    }

    /// The HUD was built (a level start): the next opening of the screen empties the message box.
    pub fn hud_built(&self) {
        self.st.borrow_mut().hud_fresh = true;
    }

    /// The starting state of the shown player.
    pub fn start_state(&self) -> Option<StartState> {
        self.st.borrow().screen.as_ref().map(|s| s.start.clone())
    }

    fn snapshot(&self, p: Guid) -> StartState {
        let mut base = [0f32; stat::COUNT];
        let mut current = [0f32; stat::COUNT];
        for i in 0..stat::COUNT {
            base[i] = self.host.stat(p, Layer::Base, i as i32);
            current[i] = self.host.stat(p, Layer::Current, i as i32);
        }
        StartState {
            experience: self.experience(p),
            base,
            current,
            disciplines: self.host.disciplines(p),
        }
    }

    /// Opens the screen for `p` (`CodexSequence.Advance`, the console `advancement`; §5.1), at the end of the frame
    /// of the request. Nothing while the screen is open or for a thing that is not a player. A member: the screen
    /// starts with the member in slot 0 and goes through every member in slot order; another player: that player,
    /// then the members from slot 1 on.
    pub fn open_advancement(&self, p: Guid) -> bool {
        if self.advancing().is_some() || p == 0 || !self.host.is_player(p) {
            return false;
        }
        let members = self.members();
        let mut queue: VecDeque<Guid> = if members.contains(&p) {
            members.into_iter().collect()
        } else {
            std::iter::once(p)
                .chain(members.into_iter().skip(1))
                .collect()
        };
        let Some(first) = queue.pop_front() else {
            return false;
        };
        let fresh = std::mem::take(&mut self.st.borrow_mut().hud_fresh);
        if fresh {
            self.host.clear_messages();
        }
        self.show(first, queue);
        true
    }

    fn show(&self, p: Guid, queue: VecDeque<Guid>) {
        let start = self.snapshot(p);
        self.st.borrow_mut().screen = Some(Screen {
            player: p,
            start,
            queue,
        });
        self.host.advancement_shown(p);
    }

    /// The stats the shown player has a "+" button for.
    pub fn stat_buttons(&self, p: Guid) -> Vec<i32> {
        let human = ActorType::from_value(self.host.actor_type(p)) == ActorType::Human;
        STAT_BUTTONS
            .iter()
            .map(|&(_, s)| s)
            .filter(|&s| s != stat::FAITH || human)
            .collect()
    }

    /// The cost of raising a stat of `p` by one, `None` when it has no button or cannot be raised.
    pub fn stat_cost(&self, p: Guid, s: i32) -> Option<i32> {
        if !self.stat_buttons(p).contains(&s) {
            return None;
        }
        let clan = self.host.clan(p);
        let limit = self
            .data
            .stat_limit(clan.as_deref(), s, self.host.stat_maximum(p, s));
        cost::stat_cost(s, self.host.stat(p, Layer::Base, s), &limit)
    }

    /// The level of `p`'s instance of a discipline, `None` without one.
    pub fn discipline_level(&self, p: Guid, name: &str) -> Option<i32> {
        self.host
            .disciplines(p)
            .into_iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, l)| l)
    }

    /// The cost of raising `p`'s discipline by one level, `None` when it cannot be raised (no instance, level
    /// 4, a failed stat requirement, an unknown discipline).
    pub fn discipline_cost(&self, p: Guid, name: &str) -> Option<i32> {
        let level = self.discipline_level(p, name)?;
        let d = self.data.discipline(name)?;
        for &(s, v) in &d.requirements {
            let cur = self.host.stat(p, Layer::Current, s);
            let ok = if v > 0.0 { cur >= v } else { cur <= -v };
            if !ok {
                return None;
            }
        }
        let clan = self.host.clan(p);
        let m = self.data.multiplier(clan.as_deref(), d);
        cost::discipline_cost(d.xpc, level, d.group_cost, d.first_in_group, m)
    }

    fn spend(&self, p: Guid, cost: i32) -> bool {
        let mut st = self.st.borrow_mut();
        let e = st.xp.entry(p).or_default();
        if e.available < cost {
            return false;
        }
        e.available -= cost;
        true
    }

    /// A click on a stat "+": with a cost the available experience covers, the base value rises by one
    /// and the current value follows through the effects.
    pub fn buy_stat(&self, s: i32) -> bool {
        let Some(p) = self.advancing() else {
            return false;
        };
        let Some(c) = self.stat_cost(p, s) else {
            return false;
        };
        if !self.spend(p, c) {
            return false;
        }
        let b = self.host.stat(p, Layer::Base, s);
        self.host.store_stat(p, Layer::Base, s, b + 1.0);
        self.host.recompute_stat(p, s);
        self.host.refresh_panes(p);
        true
    }

    /// A click on a discipline "+": the level rises by one (a level other than −1 also brings the next
    /// discipline of the group at −1).
    pub fn buy_discipline(&self, name: &str) -> bool {
        let Some(p) = self.advancing() else {
            return false;
        };
        let (Some(c), Some(level)) = (
            self.discipline_cost(p, name),
            self.discipline_level(p, name),
        ) else {
            return false;
        };
        if !self.spend(p, c) {
            return false;
        }
        let name = self
            .data
            .discipline(name)
            .map_or_else(|| name.to_ascii_lowercase(), |d| d.name.clone());
        self.host.set_discipline_level(p, &name, level + 1);
        self.host.refresh_panes(p);
        true
    }

    /// Reset (`ADVresetButton`, ESCAPE; §5.7): the shown player is back at its starting state, which stays the
    /// starting state; the message box is emptied.
    pub fn reset(&self) -> bool {
        let Some((p, s)) = self
            .st
            .borrow()
            .screen
            .as_ref()
            .map(|x| (x.player, x.start.clone()))
        else {
            return false;
        };
        self.st.borrow_mut().xp.insert(p, s.experience);
        for i in 0..stat::COUNT {
            self.host.store_stat(p, Layer::Base, i as i32, s.base[i]);
            self.host
                .store_stat(p, Layer::Current, i as i32, s.current[i]);
        }
        self.host.restore_disciplines(p, &s.disciplines);
        self.host.clear_messages();
        self.host.refresh_panes(p);
        true
    }

    /// OK (`ADVokButton`, ENTER; §5.8): the shown player's purchases stay; the next player is shown with its own
    /// starting state, or the screen closes.
    pub fn ok(&self) -> Outcome {
        let Some(mut screen) = self.st.borrow_mut().screen.take() else {
            return Outcome::Nothing;
        };
        match screen.queue.pop_front() {
            Some(next) => {
                self.show(next, screen.queue);
                Outcome::Next(next)
            }
            None => {
                self.host.advancement_ok(screen.player, &screen.start);
                self.host.advancement_closed();
                Outcome::Closed
            }
        }
    }

    /// The screen closes keeping the purchases (a scripted camera shot starts, every screen is reset; §5.8).
    pub fn close_advancement(&self) {
        if self.st.borrow_mut().screen.take().is_some() {
            self.host.advancement_closed();
        }
    }

    /// A control is used.
    pub fn control(&self, c: &Control) -> Outcome {
        if self.advancing().is_none() {
            return Outcome::Nothing;
        }
        match c {
            Control::Stat(s) => {
                if self.buy_stat(*s) {
                    Outcome::Bought
                } else {
                    Outcome::Nothing
                }
            }
            Control::Discipline(n) => match self.visible_discipline(*n) {
                Some(d) if self.buy_discipline(&d) => Outcome::Bought,
                _ => Outcome::Nothing,
            },
            Control::Reset => {
                self.reset();
                Outcome::Reset
            }
            Control::Ok => self.ok(),
        }
    }

    /// A click on a pane element (released button): the control of that element, if any.
    pub fn click(&self, element: &str) -> Outcome {
        if let Some(c) = super::discpane::PaneControl::of_element(element) {
            self.pane_control(c);
            return Outcome::Nothing;
        }
        match Control::of_element(element) {
            Some(c) => self.control(&c),
            None => Outcome::Nothing,
        }
    }

    /// A cost line: the format's text filled by the `FormatNLS` rule (natives_codex §10) with the
    /// tokens `%s<name>%d<cost>`, so the name and the number are looked up again as keys.
    fn cost_line(&self, format_key: &str, name: &str, cost: i32) -> String {
        let text = self.host.text(format_key);
        let tokens = format!("%s{name}%d{cost}");
        let out =
            crate::services::codex::fill_placeholders(text.as_bytes(), tokens.as_bytes(), |k| {
                self.host.text(&String::from_utf8_lossy(k)).into_bytes()
            });
        String::from_utf8_lossy(&out).into_owned()
    }

    /// The hover text of a "+" button of the open screen, `None` for other elements and for a stat without a
    /// cost.
    pub fn hover_text(&self, element: &str) -> Option<HoverText> {
        let p = self.advancing()?;
        let avail = self.experience(p).available;
        match Control::of_element(element)? {
            Control::Stat(s) => {
                let c = self.stat_cost(p, s)?;
                let name = self.host.text(key::stat_name(s)?);
                let red = avail < c;
                Some(HoverText {
                    lines: vec![self.cost_line(key::STATCOST, &name, c)],
                    red,
                    colour: if red { COST_RED } else { COST_WHITE },
                })
            }
            Control::Discipline(n) => {
                let d = self.visible_discipline(n)?;
                let mut lines = vec![self.host.discipline_rollover(&d)];
                let mut red = false;
                if let Some(c) = self.discipline_cost(p, &d) {
                    // The display name: the text of the key equal to the `game.ndd` name.
                    let name = self.host.text(&d);
                    lines.push(self.cost_line(key::DISCCOST, &name, c));
                    red = avail < c;
                }
                Some(HoverText {
                    lines,
                    red,
                    colour: if red { COST_RED } else { COST_WHITE },
                })
            }
            Control::Reset | Control::Ok => None,
        }
    }
}

/// The `SetupAdvance` / `Advance` request of `natives seq` §6.3 (revision 2) and `party` §5.8, for the location
/// sequence service: the set-up is remembered; an `Advance` is a request carried out at the end of the frame; when the
/// screen it opened closes and the set-up's n ≥ 0, the party is sent to the set-up location with entry n in the next
/// frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdvanceSetup {
    /// The remembered location, scene file name (until an `Advance` applies it) and n.
    pub location: Option<(i32, i32)>,
    pub scene: Option<Vec<u8>>,
    /// The pending `Advance` of this frame.
    pub request: Option<Guid>,
    /// A jump due in the next frame (after a closing).
    pub jump: Option<(i32, i32)>,
    /// The jump of a closing in an earlier frame, carried out at the end of this frame ([`AdvanceSetup::end_frame`]).
    pub due: Option<(i32, i32)>,
}

/// What the end of the frame does for an `Advance` request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdvanceRequest {
    /// The remembered scene to apply to the location first (as `ChangeScene`), then forgotten.
    pub scene_change: Option<(i32, Vec<u8>)>,
    /// The thing named to `Advance` (the screen opens when it is a player).
    pub thing: Guid,
}

impl AdvanceSetup {
    /// `SetupAdvance` on a known location: remembered, replacing an earlier set-up.
    pub fn setup(&mut self, location: i32, scene: &[u8], n: i32) {
        self.location = Some((location, n));
        self.scene = Some(scene.to_vec());
    }

    /// `Advance(thing)`: the request.
    pub fn request(&mut self, thing: Guid) {
        self.request = Some(thing);
    }

    /// At the end of the frame: the pending request, if any.
    pub fn take_request(&mut self) -> Option<AdvanceRequest> {
        let thing = self.request.take()?;
        let scene_change = match (self.location, self.scene.take()) {
            (Some((loc, _)), Some(s)) => Some((loc, s)),
            _ => None,
        };
        Some(AdvanceRequest {
            scene_change,
            thing,
        })
    }

    /// The screen closed (OK on its last member): with a set-up n ≥ 0 the jump of the next frame is due.
    pub fn closed(&mut self) {
        if let Some((loc, n)) = self.location
            && n >= 0
        {
            self.jump = Some((loc, n));
        }
    }

    /// In the frame after the closing: the jump (location, entry), as by `Jump(location, n)`.
    pub fn take_jump(&mut self) -> Option<(i32, i32)> {
        self.jump.take()
    }

    /// The end of a frame: the jump of a closing made in an earlier frame (carried out now, in the frame after the
    /// closing click, §5.8: released at t = 382, the location entered at t = 383); a closing of this frame becomes due
    /// at the end of the next one.
    pub fn end_frame(&mut self) -> Option<(i32, i32)> {
        let now = self.due.take();
        self.due = self.jump.take();
        now
    }
}
