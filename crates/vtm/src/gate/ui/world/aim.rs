//! What a press would do, decided once for the picture, the press and the menu.
//!
//! | field | rule that gives it |
//! |---|---|
//! | `answer` of a strike | `Gate::strike_reason` (over `possible`), `can_hit`, `way` |
//! | `answer` of a power | `blood_reason` with the pointed foe as the target |
//! | `answer` of a thing | `site_reason`, `site_way`, `way` |
//! | `answer` while something runs | the table of `ui/queue.rs` (`prospect`) |
//! | `chance`, `harm`, `kill` | `odds::weigh` over `offense`, `defending`, `shelter`, `enemy_guard`, `terms` |
//! | `walk` | `way` and `foresee`, the walker's own steps |
//! | `hits`, `area` | `sweep_targets` and `can_hit`, as `impact` uses them |
//! | `why` | `open_side`, `walk_penalty`, `guard_note` and the modifiers of `offense` |
//! | `cost` | `Attack::fire`, `Power::costs_blood`, `Art::cost`, `Art::spends_will` |
//!
//! The rules know no free strike against somebody who walks away, so no
//! warning speaks of one.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Foe(usize),
    /// A member of the company. Zero is the hero.
    Friend(usize),
    Thing(usize),
    Ground(Pos),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Walk,
    Strike(Attack),
    Power(vitae::Power),
    Use,
    Talk,
    Take,
    Climb,
    /// Leads the company as this person from now on.
    Lead,
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Yes,
    /// Kept until the running movement ends.
    Later,
    No(String),
}

/// Health boxes a hit takes: hardly ever fewer, usually, hardly ever more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Harm {
    pub least: u8,
    pub usual: u8,
    pub most: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Plus,
    Minus,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub at: Pos,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// The action of this turn.
    pub action: bool,
    pub blood: u8,
    pub will: u8,
    /// Arrows, rounds, flasks or stakes.
    pub ammo: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    pub on: Target,
    pub deed: Deed,
    /// The attack a walk leads up to when it cannot fall in this turn.
    pub toward: Option<Attack>,
    pub answer: Answer,
    pub chance: Option<f32>,
    /// Cover of shooter and victim sampled at the point of the shot.
    pub cover: Option<(u8, u8)>,
    pub harm: Option<Harm>,
    pub kill: Option<f32>,
    pub walk: Option<Rc<path::Trail>>,
    pub area: Option<Area>,
    /// Everybody it reaches, the target first.
    pub hits: Vec<usize>,
    /// At most four, the strongest first.
    pub why: Vec<(Sign, &'static str)>,
    pub warn: Vec<String>,
    /// Which move of a combined turn this is, and its dice.
    pub link: Option<(u8, u8)>,
    pub cost: Cost,
}
impl Aim {
    pub fn new(on: Target, deed: Deed) -> Self {
        Self {
            on,
            deed,
            toward: None,
            answer: Answer::Yes,
            chance: None,
            cover: None,
            harm: None,
            kill: None,
            walk: None,
            area: None,
            hits: Vec::new(),
            why: Vec::new(),
            warn: Vec::new(),
            link: None,
            cost: Cost::default(),
        }
    }
    pub fn no(mut self, why: impl Into<String>) -> Self {
        self.answer = Answer::No(why.into());
        self
    }
    pub fn works(&self) -> bool {
        self.answer == Answer::Yes
    }
    pub fn reason(&self) -> Option<&str> {
        match &self.answer {
            Answer::No(why) => Some(why),
            _ => None,
        }
    }
}

/// What lies under the pointer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pointed {
    pub on: Option<Action>,
    /// A place on the ground, and whether anybody can stand there.
    pub ground: Option<(Pos, bool)>,
}
impl Pointed {
    /// A command that already names its place.
    pub fn at(cmd: Action) -> Self {
        match cmd {
            Action::Move(p) => Self {
                on: None,
                ground: Some((p, true)),
            },
            _ => Self {
                on: Some(cmd),
                ground: None,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Shift: only walk there.
    pub walk: bool,
    /// Ctrl: attack whatever stands there.
    pub force: bool,
    /// The key for the view cones: climb straight up instead of walking.
    pub climb: bool,
}

impl Gate {
    pub(in crate::gate) fn modifiers(&self) -> Held {
        Held {
            walk: self.keys.shifted(),
            force: self.keys.ctrl(),
            climb: self.hud.cones,
        }
    }

    /// The one answer. Nothing in the game is different afterwards, only the
    /// last way is remembered.
    pub(in crate::gate) fn aim(&mut self, h: &Handle, at: Pointed, held: Held) -> Aim {
        let (cmd, on) = match (at.on, at.ground) {
            (Some(cmd @ (Action::Target(i) | Action::Against(i, _))), _) if i >= self.team() => {
                (cmd, Target::Foe(i))
            }
            (Some(cmd @ Action::Target(i)), _) => (cmd, Target::Friend(i)),
            (Some(cmd @ Action::Focus(p)), _) => match self.campaign.party.index(p) {
                Some(i) => (cmd, Target::Friend(i)),
                None => return Aim::new(Target::Nothing, Deed::None),
            },
            (Some(cmd @ Action::Site(i)), _) if i < self.sites.len() => (cmd, Target::Thing(i)),
            (Some(_), _) => return Aim::new(Target::Nothing, Deed::None),
            (None, None) => {
                return Aim::new(Target::Nothing, Deed::None).no("Nobody can walk there.");
            }
            (None, Some((p, true))) => (Action::Move(p), Target::Ground(p)),
            (None, Some((p, false))) => {
                return Aim::new(Target::Ground(p), Deed::None).no("Nobody can walk there.");
            }
        };
        let kind = match cmd {
            Action::Against(_, k) => Some(k),
            _ => None,
        };
        // A walk that gives way or is waited for has ended by then.
        let order = self.order_for(on, kind, held);
        let late = match self.prospect(order) {
            Ok(late) => late,
            Err(why) => return Aim::new(on, Deed::None).no(why),
        };
        let walk = self.walk.take_if(|w| w.who == HERO);
        self.hud.world.moving = walk.is_some();
        let mut aim = self.meant(on, kind, held);
        // While something else runs as well nobody knows yet how it ends.
        // What is meant is kept all the same.
        if aim.reason().is_none() && (!late || self.ready()) {
            aim = self.weigh_deed(h, aim, held);
        }
        self.hud.world.moving = false;
        if walk.is_some() {
            self.walk = walk;
        }
        if late && aim.reason().is_none() {
            aim.answer = Answer::Later;
        }
        aim
    }

    /// The command the queue would see for this press.
    pub(in crate::gate) fn order_for(&self, on: Target, k: Option<Attack>, held: Held) -> Action {
        match on {
            Target::Foe(i) if held.walk => Action::Move(self.units[i].at),
            Target::Foe(i) if self.spares(i, k, held) => Action::Approach(i),
            Target::Foe(i) => match (k, self.hud.world.power) {
                (None, Some(p)) => Action::Cast(p, i),
                _ => Action::Against(i, self.weapon_for(k)),
            },
            Target::Friend(i) if held.walk => Action::Move(self.units[i].at),
            Target::Friend(i) => Action::Target(i),
            Target::Thing(i) => Action::Site(i),
            Target::Ground(p) => Action::Move(p),
            Target::Nothing => Action::Block,
        }
    }

    /// The attack a press makes: the prepared one, else the weapon in hand.
    pub(in crate::gate) fn weapon_for(&self, k: Option<Attack>) -> Attack {
        if self.rules.extra.is_some() {
            return self.primary();
        }
        k.or(self.armed).unwrap_or_else(|| self.primary())
    }

    /// Watchmen and knights who have done nothing. Only a held key or a line
    /// of the menu turns on them, never a plain press.
    fn spares(&self, i: usize, kind: Option<Attack>, held: Held) -> bool {
        kind.is_none() && !held.force && self.phase == Phase::Explore && self.harmless(i)
    }

    fn harmless(&self, i: usize) -> bool {
        self.units[i].kind.neutral() && !self.units[i].engaged
    }

    /// What the press is for, and what forbids it at first sight. Numbers and
    /// ways come afterwards.
    fn meant(&self, on: Target, kind: Option<Attack>, held: Held) -> Aim {
        let aim = |deed| Aim::new(on, deed);
        let never = |why: &str| aim(Deed::None).no(why);
        let world = &self.hud.world;
        match on {
            Target::Foe(i) if self.units[i].unseen() => never("You cannot see that foe."),
            Target::Foe(i) if !self.units[i].alive() => never("They are already down."),
            Target::Foe(_) if held.walk => aim(Deed::Walk),
            Target::Foe(i) if self.spares(i, kind, held) => {
                if self.armed.is_some() || world.power.is_some() {
                    never("They mean you no harm. Hold Ctrl to attack.")
                } else {
                    aim(Deed::Walk)
                }
            }
            Target::Foe(i) => match (kind, world.power) {
                (None, Some(p)) => aim(Deed::Power(p)),
                // Out of sight there is nothing to strike yet.
                _ if self.phase == Phase::Explore
                    && self.action_free()
                    && self.hud.views.visible.get(i) != Some(&true) =>
                {
                    aim(Deed::Walk)
                }
                _ => aim(Deed::Strike(self.weapon_for(kind))),
            },
            Target::Friend(_) if held.force => never("You cannot attack your own group."),
            Target::Friend(HERO) => never("You already lead as this person."),
            Target::Friend(_) if held.walk => aim(Deed::Walk),
            Target::Friend(_) => match self.order_block() {
                Some(why) => aim(Deed::Lead).no(why),
                None => aim(Deed::Lead),
            },
            Target::Thing(_) if held.walk => aim(Deed::Walk),
            Target::Thing(_) if held.force => never("That cannot be attacked."),
            Target::Thing(i) => {
                let aim = aim(self.site_verb(i).0);
                match self.site_reason(i) {
                    Some(why) => aim.no(why),
                    None => aim,
                }
            }
            Target::Ground(_) if held.force => never("Nobody stands there."),
            Target::Ground(_) if !held.walk && (self.armed.is_some() || world.power.is_some()) => {
                never("Choose a foe, or right-click to stop aiming.")
            }
            Target::Ground(p) if held.climb && !held.walk && self.slope(p) => aim(Deed::Climb),
            Target::Ground(_) => aim(Deed::Walk),
            Target::Nothing => aim(Deed::None),
        }
    }

    /// The numbers, the way and the last reasons for a deed.
    fn weigh_deed(&mut self, h: &Handle, aim: Aim, held: Held) -> Aim {
        match (aim.on, aim.deed) {
            (Target::Foe(i), Deed::Strike(k)) => self.aim_strike(h, i, k),
            (Target::Foe(i), Deed::Power(p)) => self.aim_power(h, i, p),
            (Target::Foe(i), Deed::Walk) => {
                let mut aim = self.aim_walk(h, aim.on, self.units[i].at, Goal::Enemy(i));
                if self.phase == Phase::Explore && self.harmless(i) {
                    aim.warn
                        .push("They mean you no harm. Hold Ctrl to attack.".into());
                }
                aim
            }
            (Target::Friend(i), Deed::Walk) => {
                self.aim_walk(h, aim.on, self.units[i].at, Goal::Ground)
            }
            (Target::Thing(i), Deed::Walk) => {
                let s = &self.sites[i];
                self.aim_walk(h, aim.on, s.stand.unwrap_or(s.at), Goal::Ground)
            }
            (Target::Thing(i), Deed::Use | Deed::Talk | Deed::Take) => self.aim_thing(h, i, aim),
            (Target::Ground(p), Deed::Climb) => self.aim_climb(h, p, aim),
            (Target::Ground(p), Deed::Walk) => {
                let walk = self.aim_walk(h, aim.on, p, Goal::Ground);
                // Shift only walks. Everybody else climbs where no way leads.
                if walk.walk.is_some() || held.walk {
                    return walk;
                }
                self.climb_instead(h, p).unwrap_or(walk)
            }
            _ => aim,
        }
    }

    fn aim_thing(&mut self, h: &Handle, i: usize, mut aim: Aim) -> Aim {
        if let Some(dest) = self.site_way(h, i) {
            aim.walk = self.trail(h, dest, Goal::Site(i));
            if aim.walk.is_none() {
                return aim.no(self.no_route());
            }
        }
        aim
    }

    /// Half a metre up or down is enough for a climb.
    pub(super) fn slope(&self, p: Pos) -> bool {
        (self.hero().at[2] - self.map.locate(p).1[2]).abs() >= METRE * 0.5
    }

    /// A climb to a place nobody can walk to, if there is a way for it.
    fn climb_instead(&mut self, h: &Handle, p: Pos) -> Option<Aim> {
        let free = self.movable() && self.stamina() > 0.5;
        if !free || !self.slope(p) {
            return None;
        }
        self.trail(h, p, Goal::Climb)?;
        Some(self.aim_climb(h, p, Aim::new(Target::Ground(p), Deed::Climb)))
    }

    fn aim_climb(&mut self, h: &Handle, p: Pos, mut aim: Aim) -> Aim {
        aim.cost.action = self.phase == Phase::Player || self.rules.stepping;
        match self.climb_reason() {
            Some(why) => aim.no(why),
            // How far it gets is rolled, so no way is promised.
            None if self.trail(h, p, Goal::Climb).is_some() => aim,
            None => aim.no("No way up or down there from here."),
        }
    }

    /// Only walking, as far as the movement of this turn allows.
    pub(super) fn aim_walk(&mut self, h: &Handle, on: Target, to: Pos, goal: Goal) -> Aim {
        let mut aim = Aim::new(on, Deed::Walk);
        aim.walk = self.trail(h, to, goal);
        let Some(way) = &aim.walk else {
            let why = self.walk_reason();
            return aim.no(why);
        };
        let still = way
            .points
            .last()
            .is_none_or(|&b| distance(self.hero().at, b) < 0.25);
        if let Some(i) = way.held {
            let text = self.in_the_way(i);
            if still {
                return aim.no(text);
            }
            aim.warn.push(text);
        } else if still {
            return aim.no("You already stand there.");
        }
        aim
    }

    /// Why no step is possible at all.
    pub(in crate::gate) fn walk_reason(&self) -> String {
        if self.hero().hostile().bound() {
            self.binding_hint()
        } else if !self.movable() {
            self.reason(Action::Move(self.hero().at))
        } else if self.phase == Phase::Player && self.hero().condition.prone {
            "Stand up first.".into()
        } else if self.stamina() <= 0.5 {
            "No movement left this turn.".into()
        } else if self.phase == Phase::Player && self.drags(HERO).is_some() {
            self.stuck()
        } else {
            "No way there from here.".into()
        }
    }

    fn aim_power(&self, h: &Handle, i: usize, p: vitae::Power) -> Aim {
        let mut aim = Aim::new(Target::Foe(i), Deed::Power(p));
        aim.cost = p.price();
        aim.hits.push(i);
        match self.power_at(h, p, i) {
            Some(why) => aim.no(why),
            None => aim,
        }
    }

    /// Asks the rule of the power with this foe as the target.
    pub(in crate::gate) fn power_at(
        &self,
        h: &Handle,
        p: vitae::Power,
        i: usize,
    ) -> Option<&'static str> {
        let eye = &self.hud.world.eye;
        eye.set(Some(i));
        let why = self.blood_reason(p).or_else(|| self.spot_reason(h, p));
        eye.set(None);
        why
    }

    /// Whether a power can be used at all now. One that needs a foe is ready
    /// when anybody in this place would do, not only the marked one. One that
    /// needs no aim is ready when the last picture has shown somebody for it.
    pub(in crate::gate) fn power_reason(&self, p: vitae::Power) -> Option<&'static str> {
        let first = self.blood_reason(p);
        if p.reach() != vitae::Reach::Foe {
            let near = self.hud.world.around.as_ref();
            return first.or_else(|| self.around_reason(p, near?));
        }
        first?;
        let eye = &self.hud.world.eye;
        let any = (self.team()..self.units.len()).any(|i| {
            eye.set(Some(i));
            self.blood_reason(p).is_none()
        });
        eye.set(None);
        first.filter(|_| !any)
    }
}
