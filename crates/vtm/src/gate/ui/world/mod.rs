//! What the pointer means in the world: one answer for the picture, the press
//! and the menu.
use super::super::*;
use super::window::{Win, Window};
use std::rc::Rc;

pub(in crate::gate) mod aim;
pub(in crate::gate) mod called;
pub(in crate::gate) mod chain;
pub(crate) mod ground;
pub(in crate::gate) mod menu;
pub(in crate::gate) mod names;
pub(in crate::gate) mod outline;
pub(in crate::gate) mod pace;
pub(in crate::gate) mod path;
pub(in crate::gate) mod plates;
pub(in crate::gate) mod pointer;
pub(in crate::gate) mod press;
#[cfg(test)]
pub(in crate::gate) mod proof;
pub(in crate::gate) mod ring;
pub(in crate::gate) mod rise;
pub(super) mod selection;
pub(in crate::gate) mod strike;
pub(in crate::gate) mod tags;
#[cfg(test)]
mod tests;
pub(in crate::gate) mod things;
pub(in crate::gate) mod turns;

pub(in crate::gate) use aim::{Aim, Answer, Deed, Held, Pointed, Target};

/// What the world remembers between two pictures.
#[derive(Default)]
pub struct World {
    pub search: path::Search,
    /// The same for a climb.
    pub climb: path::Search,
    /// The own walk is set aside while a question is asked.
    pub moving: bool,
    /// The answer for the picture that is shown.
    pub aim: Option<Rc<Aim>>,
    /// What a blow at each part of the body would do, while one is chosen.
    pub called: Option<called::Called>,
    /// What a click on the marked foe would do, for the plate at the top.
    pub marked: Option<Rc<Aim>>,
    /// The way to the marked foe, kept apart from the way to the pointer.
    pub beside: path::Search,
    /// The same for every creature with a window of its own.
    pub weighed: Vec<Weighed>,
    /// The foe a power is asked about, instead of the marked one.
    pub eye: std::cell::Cell<Option<usize>>,
    /// Who and what is near, for the powers that need no aim. None before the
    /// first picture and for somebody without powers.
    pub around: Option<discipline::Around>,
    /// Movements do not count while the bar asks what can be done.
    pub calm: std::cell::Cell<bool>,
    /// A power that waits for its target.
    pub power: Option<vitae::Power>,
    /// Several moves for one turn, while they are put together.
    pub chain: Option<chain::Chain>,
    /// A key chose the marked foe while the pointer rested here.
    pub by_key: Option<[f32; 2]>,
    /// The kind of attack that was used last.
    /// With the weapon in hand at that time.
    pub last: Option<(Attack, Attack)>,
    /// What the first of two presses has shown.
    pub shown: Option<(usize, Deed)>,
    /// The lines of the menu that is open.
    pub menu: Option<menu::Choices>,
    /// The left button went down on open ground and is still held.
    pub follow: Option<u32>,
    pub(super) selection: Option<selection::Selection>,
    /// Camera-relative heading of the keyboard walk in progress.
    pub steering: Option<[f32; 2]>,
    /// The last starting angle applied in this room.
    pub applied_tilt: Option<(u64, u8)>,
    /// What the walls hide from the guards.
    pub watch: std::cell::RefCell<ring::Watch>,
    /// The names of all things, while they are shown.
    pub names: Vec<names::Name>,
    /// The numbers over the figures.
    pub rise: rise::Rise,
    /// Why the last press did nothing, for the sign at the pointer.
    pub refused: Option<press::Refusal>,
    /// The lines around what the pointer is on.
    pub glow: std::cell::RefCell<outline::Glow>,
}

/// What the usual blow at a foe would do, and the way that was found to it.
pub struct Weighed {
    foe: usize,
    aim: Aim,
    way: path::Search,
}

impl World {
    /// Puts away what belongs to one figure and one turn.
    pub fn let_go(&mut self) -> bool {
        let shown = self.shown.take().is_some() | self.chain.take().is_some();
        self.power.take().is_some() || shown
    }
}

impl Gate {
    /// Asks once per picture what the pointer means, and keeps the answer
    /// for everything that is drawn.
    pub(in crate::gate) fn look_at(&mut self, h: &Handle, at: Pointed) {
        self.hud.world.aim = None;
        self.hud.world.marked = None;
        self.watch_harm();
        self.weigh_chain(h);
        // The bar and the page of powers ask this for everything they show.
        self.hud.world.around = self.campaign.vitae().map(|_| self.around(h));
        self.hud.world.names.clear();
        let views = &mut self.hud.views;
        views.path.clear();
        views.aim = None;
        views.walkable = false;
        let own = self.walk.as_ref().filter(|w| w.who == HERO);
        let walking = own.is_some();
        if let Some(walk) = own {
            views.path.extend(walk.route.iter().copied());
            views.walkable = true;
        }
        if self.panel != Panel::World || self.cinematic() || self.phase == Phase::Defeat {
            return;
        }
        if self.new_screen() && self.names_on() {
            self.hud.world.names = self.names(h);
        }
        let aim = self.aim(h, at, self.modifiers());
        if !walking && matches!(self.phase, Phase::Explore | Phase::Player) {
            let views = &mut self.hud.views;
            views.aim = at.ground.map(|g| g.0);
            if let Some(way) = &aim.walk {
                views.path.extend(way.points.iter().copied());
                views.walkable = aim.reason().is_none();
            }
        }
        self.hud.world.aim = Some(Rc::new(aim));
        if self.new_screen() {
            if self.phase == Phase::Player {
                self.weigh_marked(h);
            }
            self.weigh_open(h);
        }
    }

    /// What the window of a creature says of the usual blow is what the pointer
    /// says over it, with the guard this foe would choose. While something
    /// moves or others act it keeps what it said last.
    fn weigh_open(&mut self, h: &Handle) {
        let foes = self.team()..self.units.len();
        let shown = |w: &Window| match w.win {
            Win::Foe(n) if w.dies.is_none() => Some(usize::from(n)),
            _ => None,
        };
        let drawn = self.ui.windows.drawn().iter().filter_map(shown);
        let open: Vec<usize> = drawn.filter(|i| foes.contains(i)).collect();
        let world = &mut self.hud.world;
        world.weighed.retain(|w| open.contains(&w.foe));
        let own = matches!(self.phase, Phase::Explore | Phase::Player);
        if !own || !self.ready() {
            return;
        }
        for i in open {
            if !self.units[i].alive() {
                continue;
            }
            let k = self.usual_blow(i);
            let all = &mut self.hud.world.weighed;
            let old = all.iter().position(|w| w.foe == i);
            let mut way = old.map(|n| all.swap_remove(n).way).unwrap_or_default();
            std::mem::swap(&mut self.hud.world.search, &mut way);
            let aim = self.aim(h, Pointed::at(Action::Against(i, k)), Held::default());
            std::mem::swap(&mut self.hud.world.search, &mut way);
            self.hud.world.weighed.push(Weighed { foe: i, aim, way });
        }
    }
    /// The attack a plain click on this foe makes.
    pub(in crate::gate) fn usual_blow(&self, i: usize) -> Attack {
        self.target_choice(i)
            .map_or_else(|| self.primary(), |(k, _)| k)
    }
    /// What that attack would do, while the window of this foe is open.
    pub(in crate::gate) fn weighed(&self, i: usize) -> Option<&Aim> {
        let mut all = self.hud.world.weighed.iter();
        all.find(|w| w.foe == i).map(|w| &w.aim)
    }

    /// The plate at the top shows the marked foe while the pointer is elsewhere.
    /// It asks the same question as a click there, so both tell one chance.
    fn weigh_marked(&mut self, h: &Handle) {
        let Some(i) = self.marked_foe() else { return };
        let world = &mut self.hud.world;
        if (world.aim.as_ref()).is_some_and(|aim| aim.on == Target::Foe(i)) {
            return;
        }
        std::mem::swap(&mut world.search, &mut world.beside);
        let aim = self.aim(h, Pointed::at(Action::Target(i)), Held::default());
        let world = &mut self.hud.world;
        std::mem::swap(&mut world.search, &mut world.beside);
        world.marked = Some(Rc::new(aim));
    }
}
