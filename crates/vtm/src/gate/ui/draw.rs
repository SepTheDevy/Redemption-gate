//! The new main screen in the running game, in the place of the old one, with
//! the windows and everything above it. The old marks in the world stay below.
use super::{
    Ui, above, hints,
    look::{Head, Paint},
    screen::{
        self, dock, hand,
        place::{Part, Screen},
    },
    spot::{Id, Rect, Spots, Surface, Traits, within},
    window::Win,
    windows::{crowd, parts},
    wire::Behind,
    world::{plates, rise, selection, tags},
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
        c.anchor(0, 0);
        let mut ui = std::mem::take(&mut self.ui);
        self.look_again(&mut ui);
        let g = &*self;
        let pixels = g.layout().pixels;
        let place = g.arranged(pixels);
        let now = ui.wire.now;
        // What the world shows by itself lies below every part of the screen,
        // and is pressed like the figure or the thing it belongs to.
        let rows = over_the_world(g, &mut Paint::new(c, spots, &mut ui, now), &place);
        g.adopt(spots, &c.regions, Surface::World);
        plates::cover(g, spots, &rows);
        let first = spots.list.len();
        spots.on(Surface::Screen);
        let mut p = Paint::new(c, spots, &mut ui, now);
        screen::show(g, &mut p, &place);
        let awake = g.awake();
        let all = [0., 0., pixels.0 as f32, pixels.1 as f32];
        let unit = p.ui.unit.scale;
        if awake {
            p.part(all, unit, |p| {
                hints::line::line(g, p, &place);
                if !windows(g, p, &place) {
                    dock::cost::above(g, p, &dock::Dock::of(g, place.at(Part::Dock)));
                }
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
    /// The windows over the start picture or a scene, where the main screen is
    /// not drawn.
    pub(in crate::gate) fn paint_over(&mut self, c: &mut Canvas, spots: &mut Spots) {
        let Some(behind) = self.backdrop().filter(|b| *b != Behind::World) else {
            return;
        };
        c.anchor(0, 0);
        let mut ui = std::mem::take(&mut self.ui);
        let mut s = std::mem::take(&mut ui.screen);
        parts::look(self, &mut s, &ui.windows);
        ui.screen = s;
        let g = &*self;
        let pixels = g.layout().pixels;
        let place = g.arranged(pixels);
        let (now, unit) = (ui.wire.now, ui.unit.scale);
        spots.on(Surface::Screen);
        let mut p = Paint::new(c, spots, &mut ui, now);
        p.part([0., 0., pixels.0 as f32, pixels.1 as f32], unit, |p| {
            match behind {
                Behind::Title => parts::menus::title(g, p),
                Behind::Scene => parts::talk::over(g, p),
                Behind::World => {}
            }
            windows(g, p, &place);
            above::show(g, p, &place);
        });
        self.ui = ui;
    }
    /// The parts of the screen that remember something look at the game.
    fn look_again(&mut self, ui: &mut Ui) {
        let mut s = std::mem::take(&mut ui.screen);
        let load = ui.carry.as_ref().map(|c| {
            let onto = c.over.as_ref().map_or(Id::World, |o| o.0);
            (c.load, &ui.picked, onto)
        });
        hand::prepare(self, &mut s, ui.hot.map(|h| h.0), load, ui.gesture.at);
        s.choice.make_room(self, ui.wire.now);
        parts::look(self, &mut s, &ui.windows);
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
        more * screen::place::ROW * unit / pixels.1.max(1) as f32 + self.ui.screen.choice.room()
    }
}

/// Names, plates and numbers in the world. Gives back the rows of signs that
/// explain themselves.
fn over_the_world(g: &Gate, p: &mut Paint<'_, '_>, place: &Screen) -> Vec<(Rect, usize)> {
    let (w, h) = g.layout().pixels;
    let unit = p.ui.unit.scale;
    let mut rows = Vec::new();
    p.part([0., 0., w as f32, h as f32], unit, |p| {
        rows = tags::show(g, p, place);
        rise::show(g, p);
        selection::show(g, p);
    });
    rows
}

/// The open windows, the one touched last on top. Every new window gets one
/// arm in `window`: `Win::Loot => loot::show(g, p)`. It draws its frame with
/// `Paint::window` and puts its spots into the list like a part of the screen.
/// Whether the front one says why a click did nothing.
fn windows(g: &Gate, p: &mut Paint<'_, '_>, place: &Screen) -> bool {
    for n in 0..p.ui.windows.drawn().len() {
        let win = p.ui.windows.drawn()[n].win;
        #[cfg(test)]
        if let Some(draw) = p.ui.wire.probe {
            draw(g, p, win);
            continue;
        }
        match win {
            Win::Examine => g.items_card(p),
            Win::Party if g.items.crowd => crowd::show(g, p),
            Win::Tip(n) => kept(p, n),
            _ => parts::show(g, p, win),
        }
    }
    g.answer(p, place)
}

/// A tooltip that stays open.
fn kept(p: &mut Paint<'_, '_>, n: u8) {
    let Some(tip) = p.ui.pins.get(n).cloned() else {
        return;
    };
    p.window(Win::Tip(n), &Head::default(), |p, [x, y, w, _]| {
        p.tip_body([x, y, w], &tip);
    });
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
