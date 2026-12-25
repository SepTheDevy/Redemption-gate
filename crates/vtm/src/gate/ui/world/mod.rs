//! What the pointer means in the world: one answer for the picture, the press
//! and the menu.
use super::super::*;
use std::rc::Rc;

pub(in crate::gate) mod aim;
pub(in crate::gate) mod menu;
pub(in crate::gate) mod names;
pub(in crate::gate) mod pace;
pub(in crate::gate) mod path;
pub(in crate::gate) mod press;
#[cfg(test)]
pub(in crate::gate) mod proof;
pub(in crate::gate) mod strike;
#[cfg(test)]
mod tests;
pub(in crate::gate) mod things;
pub(in crate::gate) mod turns;

pub(in crate::gate) use aim::{Aim, Answer, Deed, Held, Pointed, Target};

/// What the world remembers between two pictures.
#[derive(Default)]
pub struct World {
    pub search: path::Search,
    /// The own walk is set aside while a question is asked.
    pub moving: bool,
    /// The answer for the picture that is shown.
    pub aim: Option<Rc<Aim>>,
    /// What a click on the marked foe would do, for the plate at the top.
    pub marked: Option<Rc<Aim>>,
    /// The way to the marked foe, kept apart from the way to the pointer.
    pub beside: path::Search,
    /// The foe a power is asked about, instead of the marked one.
    pub eye: std::cell::Cell<Option<usize>>,
    /// Movements do not count while the bar asks what can be done.
    pub calm: std::cell::Cell<bool>,
    /// A power that waits for its target.
    pub power: Option<vitae::Power>,
    /// The kind of attack that was used last.
    /// With the weapon in hand at that time.
    pub last: Option<(Attack, Attack)>,
    /// What the first of two presses has shown.
    pub shown: Option<(usize, Deed)>,
    /// The lines of the menu that is open.
    pub menu: Option<menu::Choices>,
    /// The left button went down on open ground and is still held.
    pub follow: Option<u32>,
}

impl Gate {
    /// Asks once per picture what the pointer means, and keeps the answer
    /// for everything that is drawn.
    pub(in crate::gate) fn look_at(&mut self, h: &Handle, at: Pointed) {
        self.hud.world.aim = None;
        self.hud.world.marked = None;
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
        if self.new_screen() && self.phase == Phase::Player {
            self.weigh_marked(h);
        }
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
