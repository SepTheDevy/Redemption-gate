//! What a press in the world does: the answer of `aim`, carried out.
use super::super::{
    Ui,
    gesture::Ms,
    spot::{Point, apart},
};
use super::*;
use crate::gate::figures::percent;
use render::world3d::projection::View;

/// How often a held button asks for a new way, and how far the pointer has
/// to be from the old end. Shorter steps would make the figure stutter.
const FOLLOW: u32 = 300;
const FOLLOW_FROM: f32 = METRE * 0.75;

/// So long the reason of a refused press stands at the pointer, in
/// milliseconds, and so far the pointer may move from it.
const REFUSED: Ms = 1800;
const NEARBY: f32 = 48.;

/// A press that did nothing, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub why: String,
    at: Point,
    since: Ms,
}

impl Gate {
    /// The answer to the key that uses the nearest thing, when there is none.
    pub(in crate::gate) fn nothing_near(&self) -> &'static str {
        if self.new_screen() {
            "Nothing to use within reach."
        } else {
            "Move closer, or choose a gold marker on the map."
        }
    }
    /// Says why nothing happens where the player looks: at the pointer on the
    /// new screen, else in the line of messages.
    fn refuse(&mut self, why: String) {
        self.hear_no();
        if self.new_screen() {
            self.hud.world.refused = Some(Refusal {
                why,
                at: self.ui.unit.design(self.ui.gesture.at),
                since: self.ui.wire.now,
            });
        } else {
            self.note = why;
        }
    }
    /// The reason of the last press, while it is fresh and the pointer rests.
    /// `ui` comes from outside: while a picture is drawn the game has none.
    pub(in crate::gate) fn refused(&self, ui: &Ui) -> Option<&str> {
        let r = self.hud.world.refused.as_ref()?;
        let moved = apart(ui.unit.design(ui.gesture.at), r.at);
        let fresh = ui.wire.now.saturating_sub(r.since) < REFUSED;
        (fresh && moved < NEARBY).then_some(&r.why)
    }

    /// What lies under the pointer, for the picture and for the press.
    pub(in crate::gate) fn pointed(&self, h: &Handle, cursor: (i32, i32)) -> Pointed {
        // Something of the interface in front hides the world behind it.
        let covered = self.new_screen() && self.world_pointer().is_none();
        if self.panel != Panel::World || covered {
            return Pointed::default();
        }
        let on = self.hud.hit(cursor);
        if (self.by_key()).is_some_and(|i| on != Some(Action::Target(i))) {
            return Pointed::default();
        }
        let ground = (on.is_none() && (self.hud.hidden || self.over_floor(cursor)))
            .then(|| {
                let layout = self.layout();
                crate::menus::rollover::ground_under_cursor(
                    h,
                    layout.virtual_point(cursor),
                    layout.size,
                    View::Full,
                )
            })
            .flatten()
            .map(|g| (g.point.map(|v| v as f32), g.walkable));
        Pointed { on, ground }
    }

    /// The foe a key has chosen. It counts until the mouse moves again, else
    /// the panel would name the one under a resting pointer and the strike
    /// would go to the other.
    pub(in crate::gate) fn by_key(&self) -> Option<usize> {
        let still = self.hud.world.by_key? == self.hud.mouse;
        self.marked_foe().filter(|_| still && self.new_screen())
    }

    /// True when a press there belongs to the world and not to a window.
    fn in_world(&self, at: Pointed, held: Held) -> bool {
        match at.on {
            None => true,
            // The own portrait opens the bag.
            Some(Action::Target(HERO)) => held.walk || held.force,
            Some(Action::Target(_) | Action::Site(_)) => true,
            _ => false,
        }
    }

    /// The left button went down. False means it hit something else.
    pub(in crate::gate) fn press_at(&mut self, h: &Handle, cursor: (i32, i32)) -> bool {
        let held = self.modifiers();
        self.hud.world.by_key = None;
        let at = self.pointed(h, cursor);
        if self.panel != Panel::World || !self.in_world(at, held) {
            return false;
        }
        self.press(h, at, held);
        true
    }

    pub(in crate::gate) fn press(&mut self, h: &Handle, at: Pointed, held: Held) {
        self.hud.world.refused = None;
        let aim = self.aim(h, at, held);
        if let Answer::No(why) = aim.answer {
            self.hud.world.shown = None;
            self.refuse(why);
            return;
        }
        if self.shows_first(&aim, held) {
            return;
        }
        self.hud.world.shown = None;
        self.carry_out(h, &aim);
        if matches!((aim.on, aim.deed), (Target::Ground(_), Deed::Walk))
            && self.walk.is_some()
            && self.phase == Phase::Explore
            && !self.rules.stepping
        {
            self.hud.world.follow = Some(0);
        }
    }

    /// With "Second click confirms" the first press on a foe only shows it.
    fn shows_first(&mut self, aim: &Aim, held: Held) -> bool {
        let Target::Foe(i) = aim.on else {
            return false;
        };
        // Together with others it is only chosen by the click.
        let chosen = self.hud.world.chain.is_some();
        if !self.settings.confirm || held.walk || self.phase != Phase::Player || chosen {
            return false;
        }
        let now = Some((i, aim.deed));
        if self.hud.world.shown == now {
            return false;
        }
        self.hud.world.shown = now;
        self.target = Some(i);
        let chance = aim
            .chance
            .map_or(String::new(), |c| format!(" {}.", percent(c)));
        self.note = format!("{}.{chance} Click again to do it.", self.deed_name(aim));
        true
    }

    fn carry_out(&mut self, h: &Handle, aim: &Aim) {
        if let Some(cmd) = self.command(aim) {
            self.act(h, cmd);
        }
    }

    /// The command that does what the answer says.
    pub(in crate::gate) fn command(&self, aim: &Aim) -> Option<Action> {
        Some(match (aim.on, aim.deed) {
            (_, Deed::None) => return None,
            (Target::Foe(i), Deed::Power(p)) => Action::Cast(p, i),
            (Target::Foe(i), Deed::Strike(k)) => Action::Against(i, k),
            // Too far for this turn: the walk still aims at the same strike.
            (Target::Foe(i), _) => match aim.toward.filter(|_| self.phase == Phase::Player) {
                Some(k) => Action::Against(i, k),
                None => Action::Approach(i),
            },
            (Target::Friend(i), Deed::Walk) => Action::Move(self.units[i].at),
            (Target::Friend(i), _) => Action::Target(i),
            (Target::Thing(i), Deed::Walk) => {
                let s = &self.sites[i];
                Action::Move(s.stand.unwrap_or(s.at))
            }
            (Target::Thing(i), _) => Action::Site(i),
            (Target::Ground(p), Deed::Climb) => Action::Climb(p),
            (Target::Ground(p), _) => Action::Move(self.searched(p)),
            (Target::Nothing, _) => return None,
        })
    }

    /// One press, one strike: from here if it reaches, else after the walk.
    pub(in crate::gate) fn strike_at(&mut self, h: &Handle, i: usize, k: Attack) {
        self.panel = Panel::World;
        // It falls by itself in the next moment, and at whom it has to.
        if self.compelled() {
            self.note = "The forced strike comes first.".into();
            self.hear_no();
            return;
        }
        if self.beast_rides() {
            self.note = frenzy::RIDDEN.into();
            self.hear_no();
            return;
        }
        if !self.ready() {
            self.note = self.reason(Action::Against(i, k));
            self.hear_no();
            return;
        }
        if let Some(why) = self.strike_reason(k, i) {
            self.note = why;
            self.hear_no();
            return;
        }
        self.hud.world.last = Some((k, self.primary()));
        self.hud.world.power = None;
        if self.phase == Phase::Explore {
            self.armed = None;
            self.open_attack(h, i, k);
        } else {
            self.target = Some(i);
            self.attack(h, k);
        }
    }

    /// Walks up to somebody without a blow.
    pub(in crate::gate) fn walk_up(&mut self, h: &Handle, i: usize) {
        self.panel = Panel::World;
        if self.stop_player(h) {
            return;
        }
        let Some(at) = self.units.get(i).filter(|u| u.alive()).map(|u| u.at) else {
            self.note = "They are already down.".into();
            return;
        };
        if !self.walk_to(h, HERO, at, Goal::Enemy(i)) {
            self.note = if self.range(i) <= self.reach(HERO) {
                "Close enough. Choose an attack.".into()
            } else {
                self.walk_reason()
            };
        }
    }

    /// The attack Enter repeats: the armed one, else the last one that still
    /// works on this foe, else the weapon in hand.
    pub(in crate::gate) fn next_attack(&self) -> Attack {
        let own = self.primary();
        let last =
            self.hud.world.last.filter(|&(k, with)| {
                with == own && self.target.is_some_and(|i| self.possible(k, i))
            });
        self.armed.or(last.map(|l| l.0)).unwrap_or(own)
    }

    /// The first press on a power that needs a foe. The next one in the
    /// world uses it, a second one here puts it away.
    pub(in crate::gate) fn arm_power(&mut self, h: &Handle, p: vitae::Power) {
        if self.hud.world.power.take_if(|q| *q == p).is_some() {
            self.note = "Power put away.".into();
            return;
        }
        let foes = self.team()..self.units.len();
        let mut why = None;
        for i in self.target.into_iter().chain(foes) {
            match self.power_at(h, p, i) {
                None => {
                    self.armed = None;
                    self.panel = Panel::World;
                    self.hud.world.shown = None;
                    self.hud.world.power = Some(p);
                    self.note = format!("{}. Choose a foe.", p.label());
                    return;
                }
                Some(no) => {
                    why.get_or_insert(no);
                }
            }
        }
        self.note = why
            .or_else(|| self.power_reason(p))
            .unwrap_or("Nobody here to use it on.")
            .into();
        self.hear_no();
    }

    pub(in crate::gate) fn cast_at(&mut self, h: &Handle, p: vitae::Power, i: usize) {
        self.panel = Panel::World;
        if let Some(why) = self.power_at(h, p, i) {
            self.note = why.into();
            self.hear_no();
            return;
        }
        self.hud.world.power = None;
        self.target = Some(i);
        self.blood_power(h, p);
    }

    /// Takes back an armed attack or power, and what a first press showed.
    pub(in crate::gate) fn disarm(&mut self) -> bool {
        let world = self.hud.world.let_go();
        self.armed.take().is_some() || world
    }

    /// Keeps walking after the pointer while the button stays down.
    pub(in crate::gate) fn hold_to_walk(
        &mut self,
        h: &Handle,
        cursor: (i32, i32),
        down: bool,
        dt: u32,
    ) {
        let Some(since) = self.hud.world.follow else {
            return;
        };
        if !down
            || self.panel != Panel::World
            || self.phase != Phase::Explore
            || self.rules.stepping
            || self.cinematic()
        {
            self.hud.world.follow = None;
            return;
        }
        let since = since + dt;
        self.hud.world.follow = Some(since);
        if since < FOLLOW {
            return;
        }
        let at = self.pointed(h, cursor);
        let Some((p, true)) = at.ground else {
            return;
        };
        let end = self.walk.as_ref().filter(|w| w.who == HERO);
        let end = end.and_then(|w| w.route.back().copied());
        if distance(end.unwrap_or(self.hero().at), p) < FOLLOW_FROM {
            return;
        }
        self.hud.world.follow = Some(0);
        let aim = self.aim(h, at, Held::default());
        if aim.works() && aim.deed == Deed::Walk {
            self.carry_out(h, &aim);
        }
    }
}
