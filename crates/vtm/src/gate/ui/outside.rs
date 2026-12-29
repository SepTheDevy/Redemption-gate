//! The world behind the interface. It gets the mouse only where no part of the
//! screen, no window and nothing above them was hit. A press there acts at
//! once, everything else in the interface acts when the button comes up.
//!
//! Which button does what in the world today: left acts at the press. Right
//! acts when it comes up and has not moved, so it opens the menu of a foe,
//! puts an armed move away or, with Alt, marks a place. The middle button and
//! the keys for it turn the camera, the wheel brings it nearer. As the right
//! button never turns the camera, a turn can not open a menu.
use super::{
    gesture::{Kind, Touch},
    spot::{Point, Surface},
};
use crate::{
    gate::{Gate, Panel, Phase, canvas},
    live::Handle,
};

impl Gate {
    /// Everything the player does in the world comes through here: a click, a
    /// right click and the wheel, on the ground and on what stands there.
    pub(super) fn outside(&mut self, h: &Handle, t: Touch) {
        if self.start_selection(h, t) {
            return;
        }
        if let Kind::Wheel(steps) = t.kind
            && self.panel == Panel::World
            && !self.over_screen(t.at)
        {
            self.ui.wire.zoom += steps;
        }
        self.old_touch(h, t);
    }
    /// With the new screen a foe in the world has the same menu as its tile,
    /// under the same conditions as the old one: nothing else is going on.
    pub(in crate::gate) fn offers_menu(&self, i: usize) -> bool {
        self.new_screen()
            && self.panel == Panel::World
            && self.armed.is_none()
            && self.hud.world.power.is_none()
            && (self.walk.is_none() || self.phase == Phase::Explore)
            && !self.queue.waiting()
            && i > 0
            && self.units.get(i).is_some_and(|u| u.alive())
    }
    /// How far the wheel was turned in the world since the last frame.
    pub(in crate::gate) fn wheel_in_world(&mut self) -> f32 {
        std::mem::take(&mut self.ui.wire.zoom)
    }
    /// Where the pointer is in the world. None while something of the
    /// interface is in front, or while the interface holds the mouse.
    pub(in crate::gate) fn world_pointer(&self) -> Option<Point> {
        let ui = &self.ui;
        let busy = ui.ask.is_some() || ui.menu.is_some() || ui.carry.is_some();
        (!busy && ui.hit(ui.gesture.at).on == Surface::World).then_some(ui.gesture.at)
    }
    /// Whether the way to the place under the pointer is worth showing.
    pub(in crate::gate) fn over_floor(&self, cursor: canvas::Point) -> bool {
        if self.new_screen() {
            return self.world_pointer().is_some();
        }
        cursor.1 < self.settings.bar_top() + self.layout().dy - 27
    }
    /// Where the wheel is not for the camera. The old screen has places there
    /// without a zone, the new parts have ground of their own.
    fn over_screen(&self, at: Point) -> bool {
        if self.new_screen() {
            return self.ui.hit(at).on != Surface::World;
        }
        let cursor = self.hud.old_units(at);
        let bar = self.layout().bar(cursor);
        let dock = [
            95,
            self.dock_top(),
            1090,
            self.settings.bar_top() - self.dock_top(),
        ];
        let asked = self.phase == Phase::React || self.rules.extra.is_some();
        !self.hud.hidden
            && (self.hud.over_card(cursor)
                || self.hud.over_pin(cursor)
                || self.settings.over_bar(bar)
                || asked && canvas::inside(dock, bar)
                || self.hover_minimap(cursor)
                || self.settings.log
                    && canvas::inside(self.log_rect(), self.layout().right(cursor)))
    }
}
