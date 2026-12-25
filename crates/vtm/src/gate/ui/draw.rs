//! The new main screen in the running game, in the place of the old one, with
//! the windows and everything above it. The old marks in the world stay below.
use super::{
    Ui, above,
    look::Paint,
    screen::{self, hand, place::Part},
    spot::{Id, Spots, Surface, Traits, within},
    window::Win,
};
use crate::gate::{Action, Gate, Panel, canvas::Canvas};

/// The camera is made for a bar of this many rows. More of them cover more.
const USUAL_ROWS: usize = 2;

impl Gate {
    /// Whether the new main screen is in use. The old one stays until all of
    /// its parts have a successor, except with the option `--new-screen`.
    pub(in crate::gate) fn new_screen(&self) -> bool {
        screen::READY || self.hud.new_screen
    }
    /// Draws the new main screen in place of the turn order, the small map and
    /// the bar. False when the old ones are to be drawn. The zones in `c` are
    /// the marks in the world: they are in the list afterwards, below the
    /// screen.
    pub(in crate::gate) fn paint_screen(&mut self, c: &mut Canvas, spots: &mut Spots) -> bool {
        if !self.new_screen() {
            return false;
        }
        self.adopt(spots, &c.regions, Surface::World);
        let first = spots.list.len();
        c.anchor(0, 0);
        let mut ui = std::mem::take(&mut self.ui);
        self.look_again(&mut ui);
        let g = &*self;
        let pixels = g.layout().pixels;
        let place = g.arranged(pixels);
        let now = ui.wire.now;
        spots.on(Surface::Screen);
        let mut p = Paint::new(c, spots, &mut ui, now);
        screen::show(g, &mut p, &place);
        let awake = g.awake();
        let all = [0., 0., pixels.0 as f32, pixels.1 as f32];
        let unit = p.ui.unit.scale;
        if awake {
            p.part(all, unit, |p| {
                windows(g, p);
                above::show(g, p, &place);
            });
        }
        self.ui = ui;
        let world = self.panel == Panel::World;
        shade(c, spots, first, |id| {
            awake && (world || hand::owner(id) == Some(hand::Owner::Choice))
        });
        true
    }
    /// The parts of the screen that remember something look at the game.
    fn look_again(&mut self, ui: &mut Ui) {
        let mut s = std::mem::take(&mut ui.screen);
        let load = ui.carry.as_ref().map(|c| {
            let onto = c.over.as_ref().map_or(Id::World, |o| o.0);
            (c.load, &ui.picked, onto)
        });
        hand::prepare(self, &mut s, ui.hot.map(|h| h.0), load, ui.gesture.at);
        if hand::strayed(self, &s) {
            ui.cancel();
        }
        ui.screen = s;
    }
    /// How much of the picture the bar covers at the lower edge beyond the
    /// usual, for the middle of the camera.
    pub(in crate::gate) fn covered(&self) -> f32 {
        if self.hud.hidden || self.startup {
            return 0.;
        }
        if !self.new_screen() {
            return (596 - self.settings.bar_top()) as f32 / self.layout().size.1 as f32;
        }
        let pixels = self.layout().pixels;
        let more = self.bar_sight().rows.saturating_sub(USUAL_ROWS) as f32;
        let unit = self.arranged(pixels).at(Part::Dock).unit;
        more * screen::place::ROW * unit / pixels.1.max(1) as f32
    }
}

/// The open windows, the one touched last on top. Every new window gets one
/// arm in `window`: `Win::Loot => loot::show(g, p)`. It draws its frame with
/// `Paint::window` and puts its spots into the list like a part of the screen.
fn windows(g: &Gate, p: &mut Paint<'_, '_>) {
    for n in 0..p.ui.windows.drawn().len() {
        let win = p.ui.windows.drawn()[n].win;
        // No window has come over to the new way yet.
        window(g, p, win);
    }
}
#[cfg(not(test))]
fn window(_: &Gate, _: &mut Paint<'_, '_>, _: Win) {}
/// The window a test has brought along.
#[cfg(test)]
fn window(g: &Gate, p: &mut Paint<'_, '_>, win: Win) {
    if let Some(draw) = p.ui.wire.probe {
        draw(g, p, win);
    }
}

/// What the old half of the game must know of the new parts: below them there
/// is no foe and no door. While an old window is open they do nothing at all.
fn shade(c: &mut Canvas, spots: &mut Spots, first: usize, awake: impl Fn(Id) -> bool) {
    let mut last = [0.; 4];
    for s in &mut spots.list[first..] {
        let [x, y, w, h] = s.rect;
        if !(within(last, [x, y]) && within(last, [x + w, y + h])) {
            c.regions.push((s.rect, Action::Block));
            last = s.rect;
        }
        if !awake(s.id) {
            (s.id, s.act, s.traits) = (Id::Act(Action::Block), None, Traits::NONE);
            (s.wheel, s.off, s.key) = (None, None, None);
        }
    }
    let pointer = c.pointer();
    let top = c.regions.iter().rev().find(|z| within(z.0, pointer));
    if top.is_some_and(|z| z.1 == Action::Block) {
        (c.tip, c.overflow) = (None, None);
    }
}
