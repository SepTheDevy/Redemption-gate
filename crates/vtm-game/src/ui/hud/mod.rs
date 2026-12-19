//! The single-player status bar contents: portrait bars and their refresh rules,
//! the slot layout and the selected indicator, the discipline hot slots and the current slot, the
//! active-effect icons and their blinking and the stance radios.
//!
//! The rules are plain functions and a small state ([`Hud`]) that follows the members' values the way the original
//! updates its bars: a bar changes only at the events of §2.2 (here: a change of the value it shows, seen frame by
//! frame) and at a portrait refresh. [`Hud::apply`] writes the state into
//! the elements of `statusBarSP.nui` (places, shown bars, fills, indicator images, follow check boxes).

use super::pane::Pane;

pub mod portrait;

/// The colour of an engine line of the message log: `Some` for the lines added with a colour of their
/// own (money, rank-up, new discipline group and out-of-ammo lines yellow, the death lines red), `None` for the lines
/// added with the box's colour (drawn in the text box's colour, (240, 240, 240) for `sbTextbox`).
pub fn line_colour(key: &str) -> Option<[u8; 3]> {
    match key {
        "RPG_PICKEDUPCASHDA"
        | "RPG_PICKEDUPCASHMD"
        | "RPG_NEWRANKGAINED"
        | "RPG_DISCIPLINELEARNED"
        | "RPG_OUTOFAMMO" => Some([255, 255, 0]),
        "RPG_DIED" | "RPG_DIEDV" => Some([255, 0, 0]),
        _ => None,
    }
}

/// The key of a player's death line: `RPG_DIEDV` ("%P enters torpor.") for actor type
/// `ACTOR_TYPE_VAMPIRE` (0), `RPG_DIED` ("%P dies.") for every other type.
pub fn death_line_key(actor_type: i32) -> &'static str {
    if actor_type == 0 {
        "RPG_DIEDV"
    } else {
        "RPG_DIED"
    }
}

/// The out-of-ammunition line gate of a member: its next out-of-ammo time (0 when the brain is made).
/// Whether the line is written at `now` (not while the time lies after `now`), and the time it leaves.
pub fn out_of_ammo_line(next_ms: u64, now: u64) -> (bool, u64) {
    if next_ms > now {
        (false, next_ms)
    } else {
        (true, now + OUT_OF_AMMO_REPEAT_MS)
    }
}

/// The least time between two out-of-ammunition lines of a member.
pub const OUT_OF_AMMO_REPEAT_MS: u64 = 5_000;

/// The default text colour of the message log `sbTextbox` (its layout gives no `tbtextcolor`, §15).
pub const LOG_BOX_COLOUR: [u8; 3] = [240, 240, 240];

/// The head motion a member's body motion starts: the hit reaction (`damagelight`, `damagemed`,
/// `damageheavy`) `head_impact`, a death motion `head_torpor`, `staked` `head_staked`, `frenzy` (and the
/// humanity-loss motion `humanitylost`, which the humanity end notice pairs with `head_frenzy`) `head_frenzy`, the
/// feeder's grab (`feed`, `feedwrist`) `head_bite`, the feeder's drinking (`feeding`, `feedingwrist`) `head_feed`.
/// §6 gives these two to "the member [that] starts to feed" and "the member's feeding"; the victim's motions of
/// `disciplines` §8.3 "Motions" (`embraced`, `draining` and their wrist forms) start no head motion, so a
/// member being fed on keeps its base head motion.
pub fn head_for_body(body: &str) -> Option<&'static str> {
    Some(match body {
        "damagelight" | "damagemed" | "damageheavy" => "head_impact",
        n if n.starts_with("death") || n == "deahtsun" => "head_torpor",
        "staked" => "head_staked",
        "frenzy" => "head_frenzy",
        "feed" | "feedwrist" => "head_bite",
        "feeding" | "feedingwrist" => "head_feed",
        _ => return None,
    })
}

/// The feeder's body motions at the end of its feed (`disciplines` §8.3 "Motions": its release motion at the
/// stop, its kill motion `feederdrained` at the kill by draining). §6 rev 13 "When a feed ends": with them the
/// action layer of the feeder's head is stopped (with its cross-fade), whatever head motion plays there, so the base
/// layer's idle (or `head_hurt`) shows again. The victim's head is not touched by the end of a feed: its release
/// motions (`feedreleased`, `feedreleasedwrist`) are not in this set.
pub fn body_ends_feed_face(body: &str) -> bool {
    matches!(body, "feedrelease" | "feedreleasewrist" | "feederdrained")
}

/// Whether the portrait head of party member `member` is advanced in a frame's UI update: only the heads
/// that are drawn, so while the advancement screen is open (`advanced`: the player that screen shows) only the head
/// of the character being advanced; the other members' heads stand still at their pose until the screen closes or
/// goes on to them. Without the screen every member's head.
pub fn head_advances<T: PartialEq>(member: T, advanced: Option<T>) -> bool {
    advanced.is_none_or(|a| a == member)
}

/// The head motions of the feeding face: the grab and the drinking. (Rev 13: the end of a feed stops the
/// head's action layer whatever plays there, [`body_ends_feed_face`].)
pub fn is_feed_face(head: &str) -> bool {
    matches!(head, "head_bite" | "head_feed")
}

/// The layer a head motion plays on: `head_idle` and `head_hurt` on the base layer (true), the others on
/// the action layer.
pub fn head_on_base(key: &str) -> bool {
    matches!(key, "head_idle" | "head_hurt")
}

/// Width in pixels of a portrait bar.
pub const BAR_WIDTH: i32 = 52;
/// Hot slots `sbDiscipline0` .. `sbDiscipline5`.
pub const HOT_SLOTS: usize = 6;
/// The follow flag in the second actor flags word.
pub const FOLLOW_FLAG: i32 = 4096;
/// The left edge of the indicator image in the layout (`statusBarSP.nui`: `statusIndicators<k>` at x 164); every
/// element of a portrait moves with it.
const LAYOUT_INDICATOR_X: i32 = 164;
/// Scale of the progress values written into the bar elements (the bars keep reals; the fill rule truncates).
const PROGRESS_SCALE: f32 = 1000.0;

/// The filled columns of a bar: ⌊v / (max − min) × 52⌋ for a value clamped into the range;
/// 0 for an empty range.
pub fn fill_columns(value: f32, min: f32, max: f32) -> i32 {
    if max == min {
        return 0;
    }
    let v = value.clamp(min.min(max), max.max(min));
    (f64::from(v) / f64::from(max - min) * f64::from(BAR_WIDTH)).floor() as i32
}

/// A bar's range and stored value: setting a range clamps the value into it; setting a value clamps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

impl Default for Bar {
    /// The default range 0 .. 100 of `menus` §5.8.
    fn default() -> Self {
        Bar {
            min: 0.0,
            max: 100.0,
            value: 0.0,
        }
    }
}

impl Bar {
    pub fn set_range(&mut self, min: f32, max: f32) {
        self.min = min;
        self.max = max;
        self.value = self.value.clamp(min.min(max), max.max(min));
    }

    pub fn set_value(&mut self, v: f32) {
        self.value = v.clamp(self.min.min(self.max), self.max.max(self.min));
    }

    pub fn columns(&self) -> i32 {
        fill_columns(self.value, self.min, self.max)
    }
}

/// The kind of a bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Health,
    Blood,
    Mana,
    Frenzy,
    Faith,
}

impl Kind {
    /// The element name prefix of the kind (`statusHealth<k>`, …, lower case).
    pub fn element(self) -> &'static str {
        match self {
            Kind::Health => "statushealth",
            Kind::Blood => "statusblood",
            Kind::Mana => "statusmana",
            Kind::Frenzy => "statusfrenzy",
            Kind::Faith => "statusfaith",
        }
    }

    /// The vector name of the kind (`bars.tsv`).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Health => "health",
            Kind::Blood => "blood",
            Kind::Mana => "mana",
            Kind::Frenzy => "frenzy",
            Kind::Faith => "faith",
        }
    }

    /// The middle and lower bar of a member by actor type: blood and frenzy for kindred, mana and faith for a
    /// human.
    pub fn pair(human: bool) -> (Kind, Kind) {
        if human {
            (Kind::Mana, Kind::Faith)
        } else {
            (Kind::Blood, Kind::Frenzy)
        }
    }
}

/// The left edge of the k-th member's indicator image with n members: ⌊320 − 66/2 − 40·(n − 1)⌋ + 80·k.
pub fn indicator_x(n: usize, k: usize) -> i32 {
    (320.0 - 66.0 / 2.0 - 40.0 * (n as f64 - 1.0)).floor() as i32 + 80 * k as i32
}

/// The image of the k-th indicator: the selected image (array index 1, the red frame) for the controlled member
/// when there is more than one member, else the plain image (index 0).
pub fn indicator_image(n: usize, k: usize, controlled: Option<usize>) -> usize {
    usize::from(n > 1 && controlled == Some(k))
}

/// The discipline a hot slot shows: of the disciplines (in the member's discipline order) whose quick slot is
/// `q`, the one that comes last.
pub fn hot_slot<'a>(disciplines: &[(&'a str, i32)], q: i32) -> Option<&'a str> {
    disciplines
        .iter()
        .rev()
        .find(|(_, s)| *s == q)
        .map(|(n, _)| *n)
}

/// The discipline a discipline key selects: the first, in the member's discipline order, whose quick slot is
/// `q` (key k gives quick slot k − 1 with the default bindings).
pub fn key_selects<'a>(disciplines: &[(&'a str, i32)], q: i32) -> Option<&'a str> {
    disciplines.iter().find(|(_, s)| *s == q).map(|(n, _)| *n)
}

/// The image of a hot slot: the discipline's icon, or `<icon>_R` for the current discipline.
pub fn hot_slot_image(icon: &str, current: bool) -> String {
    if current {
        format!("{icon}_R")
    } else {
        icon.to_string()
    }
}

/// The image of the current slot: `<icon>_L`.
pub fn current_slot_image(icon: &str) -> String {
    format!("{icon}_L")
}

/// The top-left corner of the i-th effect icon of a row: x = 609 − 31·i; row 0's top 305 while the status
/// bar is shown and 444 otherwise; row 1 36 higher.
pub fn icon_place(row: u8, i: usize, bar_shown: bool) -> (i32, i32) {
    let top0 = if bar_shown { 305 } else { 444 };
    (609 - 31 * i as i32, top0 - 36 * i32::from(row))
}

/// The blink alpha at phase φ = T mod 500, rounded to the nearest integer.
pub fn blink_alpha_at(phase: i64) -> u8 {
    let p = phase.rem_euclid(500) as f64;
    let a = match phase.rem_euclid(500) {
        0..=50 => 200.0 * (1.0 - p / 50.0),
        51..=250 => 0.0,
        251..=299 => 4.0 * (p - 250.0),
        _ => 200.0,
    };
    a.round() as u8
}

/// The alpha of an effect icon at frame clock T: blinking during the last 5,000 ms of a timed effect whose
/// flags lack bit 0x1, 200 otherwise. `remaining_ms` is `None` for a permanent effect.
pub fn icon_alpha(t_ms: i64, remaining_ms: Option<i64>, flags: u32) -> u8 {
    match remaining_ms {
        Some(r) if r <= 5000 && flags & 1 == 0 => blink_alpha_at(t_ms),
        _ => 200,
    }
}

/// The stances and their radios.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Attack,
    Neutral,
    Defense,
}

impl Stance {
    /// The radio element of the stance.
    pub fn radio(self) -> &'static str {
        match self {
            Stance::Attack => "sbattackradio",
            Stance::Neutral => "sbneutralradio",
            Stance::Defense => "sbdefenseradio",
        }
    }
}

/// The values of one member that the bars show.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Identity of the member (a change of the list is a party change, §3.2).
    pub key: i64,
    pub human: bool,
    pub health: f32,
    pub max_health: f32,
    pub blood: f32,
    pub blood_pool: f32,
    pub mana: f32,
    pub mana_pool: f32,
    pub frenzy: f32,
    pub faith: f32,
    pub follow: bool,
}

/// The state of one portrait's bars.
#[derive(Clone, Debug, PartialEq)]
struct Portrait {
    health: Bar,
    mid: Kind,
    low: Kind,
    bars: [Bar; 5],
    follow: bool,
}

impl Portrait {
    fn bar_mut(&mut self, k: Kind) -> &mut Bar {
        &mut self.bars[k as usize]
    }

    fn new(m: &Member) -> Portrait {
        let mut p = Portrait {
            health: Bar::default(),
            mid: Kind::Blood,
            low: Kind::Frenzy,
            bars: [Bar::default(); 5],
            follow: m.follow,
        };
        p.refresh(m);
        p
    }

    /// A portrait refresh: bars chosen by actor type, every bar set.
    fn refresh(&mut self, m: &Member) {
        let (mid, low) = Kind::pair(m.human);
        self.mid = mid;
        self.low = low;
        self.set(m, Kind::Health);
        self.set(m, mid);
        self.set(m, low);
        self.follow = m.follow;
    }

    /// Sets the bar of a kind from the member's values (range and value; faith keeps its default range).
    fn set(&mut self, m: &Member, k: Kind) {
        let (range, v) = match k {
            Kind::Health => (Some(m.max_health), m.health),
            Kind::Blood => (Some(m.blood_pool), m.blood),
            Kind::Mana => (Some(m.mana_pool), m.mana),
            Kind::Frenzy => (Some(100.0), m.frenzy),
            Kind::Faith => (None, m.faith),
        };
        let b = if k == Kind::Health {
            &mut self.health
        } else {
            self.bar_mut(k)
        };
        if let Some(r) = range {
            b.set_range(0.0, r);
        }
        b.set_value(v);
    }

    /// The bar changes of a member whose values went from `old` to `new`: a change of health sets the health
    /// bar; a stat change sets the bar of its pair that the member's actor type takes at that moment, and shows it.
    fn changed(&mut self, old: &Member, new: &Member, health_by_script: bool) {
        if (old.health != new.health || old.max_health != new.max_health) && !health_by_script {
            self.set(new, Kind::Health);
        }
        if !new.human && (old.blood != new.blood || old.blood_pool != new.blood_pool) {
            self.mid = Kind::Blood;
            self.set(new, Kind::Blood);
        }
        if new.human && (old.mana != new.mana || old.mana_pool != new.mana_pool) {
            self.mid = Kind::Mana;
            self.set(new, Kind::Mana);
        }
        if !new.human && old.frenzy != new.frenzy {
            self.low = Kind::Frenzy;
            self.set(new, Kind::Frenzy);
        }
        if new.human && old.faith != new.faith {
            self.low = Kind::Faith;
            self.set(new, Kind::Faith);
        }
        self.follow = new.follow;
    }

    /// The bar shown in a row and its filled columns.
    fn shown(&self, k: Kind) -> Option<i32> {
        match k {
            Kind::Health => Some(self.health.columns()),
            _ if k == self.mid || k == self.low => Some(self.bars[k as usize].columns()),
            _ => None,
        }
    }
}

/// The status bar's portrait state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hud {
    portraits: Vec<Portrait>,
    last: Vec<Member>,
    pub controlled: Option<usize>,
    pub stance: Option<Stance>,
    /// The stance radios are all unchecked (`hud` rev 19 §7, Q1052: the status bar built again in the other art
    /// at a scene begin), until the next refresh of the radios.
    pub radios_blank: bool,
}

impl Hud {
    /// A portrait refresh: every portrait rebuilt from the members' values.
    pub fn refresh(&mut self, members: &[Member]) {
        self.portraits = members.iter().map(Portrait::new).collect();
        self.last = members.to_vec();
    }

    /// One frame: a party change refreshes the portraits; otherwise every changed value updates its bar.
    /// `opened`: the status bar pane opened since the last frame (also a refresh).
    pub fn observe(&mut self, members: &[Member], opened: bool) {
        self.observe_with(members, opened, &[]);
    }

    /// [`Hud::observe`] where `health_by_script[k]` says that member k's health changed only through the script
    /// setters `SetActorHealth` / `SetActorMaxHealth`, which leave the health bar as it is.
    pub fn observe_with(&mut self, members: &[Member], opened: bool, health_by_script: &[bool]) {
        let keys = |v: &[Member]| v.iter().map(|m| m.key).collect::<Vec<_>>();
        if opened || keys(members) != keys(&self.last) {
            self.refresh(members);
            return;
        }
        for (k, ((p, old), new)) in self
            .portraits
            .iter_mut()
            .zip(&self.last)
            .zip(members)
            .enumerate()
        {
            p.changed(old, new, health_by_script.get(k).copied().unwrap_or(false));
        }
        self.last = members.to_vec();
    }

    /// The filled columns of member k's bar of a kind, `None` when that bar is not shown.
    pub fn columns(&self, k: usize, kind: Kind) -> Option<i32> {
        self.portraits.get(k)?.shown(kind)
    }

    /// Writes the portraits into the status bar pane: the elements of the members' slots moved to x_k
    /// and shown with the chosen bars, fills, indicator images and follow check boxes; the slots without a member
    /// hidden; the radio of the stance checked.
    pub fn apply(&self, pane: &mut Pane) {
        let n = self.portraits.len().min(4);
        // §38: the multiplayer bar's one portrait keeps its layout place in the portrait box (O `session`, every shot
        // of both roles: the bars under the head at the bar's left); the row of §3.1 is the single-player bar's
        // (VERIFICATION Q2780).
        let mp = pane.stem == "statusbarmp";
        for k in 0..4 {
            let names = [
                format!("statusindicators{k}"),
                format!("statushotspot{k}"),
                format!("statushealth{k}"),
                format!("statusblood{k}"),
                format!("statusmana{k}"),
                format!("statusfrenzy{k}"),
                format!("statusfaith{k}"),
                format!("statusparty{k}"),
            ];
            let dx = if k < n && !mp {
                indicator_x(n, k) - LAYOUT_INDICATOR_X
            } else {
                0
            };
            for name in &names {
                let Some(e) = pane.find(name) else { continue };
                let el = &mut pane.elems[e];
                el.pos.0 = el.def.pos.0 + dx;
                el.hidden = k >= n;
            }
            let Some(p) = self.portraits.get(k).filter(|_| k < n) else {
                continue;
            };
            if let Some(e) = pane.find(&names[0]) {
                pane.elems[e].image = indicator_image(n, k, self.controlled);
            }
            for kind in [
                Kind::Health,
                Kind::Blood,
                Kind::Mana,
                Kind::Frenzy,
                Kind::Faith,
            ] {
                let Some(e) = pane.find(&format!("{}{k}", kind.element())) else {
                    continue;
                };
                let bar = if kind == Kind::Health {
                    p.health
                } else {
                    p.bars[kind as usize]
                };
                let el = &mut pane.elems[e];
                el.hidden = p.shown(kind).is_none();
                el.progress = (
                    f64::from((bar.value * PROGRESS_SCALE).round()),
                    f64::from((bar.min * PROGRESS_SCALE).round()),
                    f64::from((bar.max * PROGRESS_SCALE).round()),
                );
            }
            if let Some(e) = pane.find(&names[7]) {
                pane.elems[e].checked = p.follow;
            }
        }
        if self.radios_blank {
            for r in [Stance::Attack, Stance::Neutral, Stance::Defense] {
                if let Some(e) = pane.find(r.radio()) {
                    pane.elems[e].checked = false;
                }
            }
        } else if let Some(s) = self.stance {
            for r in [Stance::Attack, Stance::Neutral, Stance::Defense] {
                if let Some(e) = pane.find(r.radio()) {
                    pane.elems[e].checked = r == s;
                }
            }
        }
    }
}
