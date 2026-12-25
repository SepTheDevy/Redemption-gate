//! The one way from the mouse to the interface. Every event of the platform is
//! tested against the picture the player saw, and what it meant goes to
//! [`Gate::touch`]. The old windows go the same way: their zones are spots like
//! all others, and what the player did there is passed on to the old half of
//! the controls.
use super::{
    Ui,
    bags::Drop,
    carry::Load,
    flow::{Order, Out},
    game::Eyes,
    gesture::{Kind, Mods, Motion, Ms, Sample, Side, Stage, Touch},
    menu::Does,
    screen::hand,
    spot::{Id, Point, Rect, Spots, Surface, Traits, Unit, within},
    view::State,
};
use crate::{
    gate::{Action, Gate, Panel, Phase, menu},
    live::Handle,
};
use vtm_platform::input::{Input, MouseButton, MouseEvent, MouseEventKind};

/// What the connection keeps between two events.
#[derive(Default)]
pub struct Wire {
    /// The zones of the old windows as the list of spots has them.
    zones: Vec<(Rect, Action)>,
    /// What the platform read from its clock in this frame.
    clock: Option<Ms>,
    /// The time of this frame, on the clock the events come from.
    pub now: Ms,
    /// A window for tests, as long as no real one has come over.
    #[cfg(test)]
    pub probe: Option<fn(&Gate, &mut super::look::Paint<'_, '_>, super::window::Win)>,
    /// Where the last tooltip was drawn, in units of the interface.
    #[cfg(test)]
    pub tip: Option<Rect>,
    /// What the new parts asked for, for tests.
    #[cfg(test)]
    pub log: Vec<Does>,
    /// How far the wheel was turned in the world in this frame.
    pub zoom: f32,
}

impl Gate {
    /// The clock of this frame. Every event carries a time of the same clock.
    pub(crate) fn clock(&mut self, ms: u32) {
        self.ui.wire.clock = Some(ms.into());
    }
    /// Without a clock, as in a test, the time goes on with the frames.
    pub(in crate::gate) fn tick_ui(&mut self, dt: u32) {
        let w = &mut self.ui.wire;
        let next = w.clock.take().unwrap_or(w.now + Ms::from(dt));
        w.now = w.now.max(next);
        // The number keys belong to the places of the bar that is shown.
        self.keys.places |= self.new_screen();
    }
    /// Lends the interface to `f`, together with a game that can be asked.
    pub(in crate::gate) fn with_ui<T>(&mut self, f: impl FnOnce(&mut Ui, &Eyes) -> T) -> T {
        let mut ui = std::mem::take(&mut self.ui);
        let screen = std::mem::take(&mut ui.screen);
        let game = Eyes {
            g: self,
            s: &screen,
        };
        let out = f(&mut ui, &game);
        ui.screen = screen;
        self.ui = ui;
        out
    }
    /// The new windows stand in the game itself, never beside an old window.
    pub(in crate::gate) fn awake(&self) -> bool {
        // The box for a drink belongs to the new screen.
        let drink = self.new_screen() && matches!(self.panel, Panel::Feeding(_));
        (self.panel == Panel::World || drink)
            && !self.hud.hidden
            && !self.startup
            && !self.lab.preview
            && !self.cinematic()
    }

    /// Whether the world goes on. An old window always stops it; behind the new
    /// ones it goes on, except in a fight and in steps.
    pub(in crate::gate) fn world_runs(&self) -> bool {
        let fight = self.phase != Phase::Explore || self.rules.stepping;
        self.panel == Panel::World && (!self.awake() || self.ui.windows.world_runs(fight, false))
    }

    // --- one picture, one list ----------------------------------------------
    /// Before a picture: its measure, its time, and the list to be filled.
    pub(in crate::gate) fn begin_picture(&mut self, (w, h): (u32, u32)) -> Spots {
        let unit = Unit::of([w, h], self.settings.interface_size as f32 / 100., None);
        let asleep = !self.awake();
        let ui = &mut self.ui;
        ui.tips.delay = self.settings.screen.tip_delay;
        ui.sleep(asleep);
        ui.frame(unit, unit.area([w, h]), ui.wire.now);
        ui.collect()
    }
    /// Puts zones of the old windows into the list, on top of what is there.
    pub(in crate::gate) fn adopt(&self, spots: &mut Spots, zones: &[(Rect, Action)], on: Surface) {
        spots.on(on).adopt(zones, |a| self.old_traits(a));
    }
    /// After a picture: from now on the player sees this one.
    pub(in crate::gate) fn take_spots(&mut self, mut spots: Spots) {
        self.liftable_cells(&mut spots);
        self.ui.wire.zones.clone_from(&self.hud.zones);
        self.with_ui(|ui, game| ui.drawn(spots, ui.wire.now, game));
    }
    /// Which zones of the old windows follow the pointer.
    fn old_traits(&self, a: Action) -> Traits {
        match a {
            Action::Item(_) | Action::Slot(_)
                if self.panel == Panel::Inventory && self.hud.details.is_none() =>
            {
                Traits::LIFT
            }
            Action::Divider(_) if self.settings.locked => Traits::NONE,
            Action::Divider(_) | Action::TurnModel | Action::Audio(menu::Edit::Slider(_)) => {
                Traits::SLIDE
            }
            Action::Target(i) if self.offers_menu(i) => Traits::MENU,
            _ => Traits::NONE,
        }
    }
    /// The places of the unlocked old bar can be dragged, also those that do
    /// nothing at the moment and have no zone of their own.
    fn liftable_cells(&self, spots: &mut Spots) {
        if self.settings.locked || self.panel != Panel::World {
            return;
        }
        spots.on(Surface::Screen);
        for &(r, ..) in &self.hud.places {
            let middle = [r[0] + r[2] / 2., r[1] + r[3] / 2.];
            let there = self.hud.zones.iter().rev().find(|z| within(z.0, middle));
            let action = there.map_or(Action::Block, |z| z.1);
            spots.adopt(&[(r, action)], |_| Traits::LIFT);
        }
    }
    /// An old window that closes takes its zones away before the next picture.
    fn sync(&mut self) {
        if self.ui.wire.zones == self.hud.zones {
            return;
        }
        let mut spots = self.ui.collect();
        self.adopt(&mut spots, &self.hud.zones, Surface::Screen);
        self.liftable_cells(&mut spots);
        let new = |s: &super::spot::Spot| !matches!(s.id, Id::Act(_));
        let old = std::mem::take(&mut self.ui.spots);
        spots.list.extend(old.into_iter().filter(new));
        self.ui.spots = spots.list;
        self.ui.wire.zones.clone_from(&self.hud.zones);
    }

    // --- events ---------------------------------------------------------------
    pub(super) fn mods(&self) -> Mods {
        Mods {
            shift: self.keys.shifted(),
            ctrl: self.keys.ctrl(),
            alt: self.keys.alt(),
        }
    }
    fn feed(&mut self, what: Motion, at: Point, ms: Ms) -> Vec<Out> {
        self.sync();
        let mods = self.mods();
        let sample = Sample { what, at, ms, mods };
        self.with_ui(|ui, game| ui.feed(sample, game))
    }
    /// What an event of the mouse meant. Nothing has happened yet.
    fn heard(&mut self, e: MouseEvent) -> Vec<Out> {
        let what = match e.kind {
            MouseEventKind::Button(MouseButton::Left, true) => Motion::Down(Side::Left),
            MouseEventKind::Button(MouseButton::Left, false) => Motion::Up(Side::Left),
            MouseEventKind::Button(MouseButton::Right, true) => Motion::Down(Side::Right),
            MouseEventKind::Button(MouseButton::Right, false) => Motion::Up(Side::Right),
            MouseEventKind::Wheel(v) => Motion::Wheel(v as f32 / 120.),
            _ => return Vec::new(),
        };
        if self.hud.card_input(e.at, e.kind) {
            if !matches!(what, Motion::Wheel(_)) {
                self.ui.forget();
            }
            return Vec::new();
        }
        let ms = match e.time_ms {
            0 => self.ui.wire.now,
            ms => ms.into(),
        };
        self.feed(what, self.hud.pixel(e.at), ms)
    }
    /// One event of the mouse, in the order they came.
    pub(in crate::gate) fn mouse(&mut self, h: &Handle, e: MouseEvent) {
        if self.new_screen() && e.kind == MouseEventKind::Button(MouseButton::Right, false) {
            self.sync();
            self.ready_menu(h, self.hud.pixel(e.at));
        }
        for out in self.heard(e) {
            self.touch(h, out);
        }
        self.tidy(h);
    }
    /// The same during a scene: what was clicked, for the scene to act on.
    pub(in crate::gate) fn scene_mouse(&mut self, e: MouseEvent) -> Option<Action> {
        self.heard(e).into_iter().find_map(|out| match out {
            Out::Touch(Touch {
                id: Id::Act(a),
                kind: Kind::Click(_),
                ..
            }) => Some(a),
            _ => None,
        })
    }
    /// Another window of the computer has the mouse now.
    pub(in crate::gate) fn unfocus(&mut self, h: &Handle) {
        let (at, now) = (self.ui.gesture.at, self.ui.wire.now);
        self.feed(Motion::Lost, at, now);
        self.tidy(h);
    }
    /// After the events of a frame: where the mouse is now. The platform does
    /// not report every step of the way.
    pub(in crate::gate) fn mouse_rests(&mut self, h: &Handle, input: &Input) {
        let held = |s: &Self| s.ui.gesture.hold().is_some_and(|h| h.stage != Stage::Spent);
        if !input.button_down(MouseButton::Left) && self.hud.late.is_empty() && held(self) {
            // The release went to somebody else.
            self.ui.forget();
            self.tidy(h);
        }
        for out in self.feed(Motion::Move, self.hud.mouse, self.ui.wire.now) {
            self.touch(h, out);
        }
    }
    /// What an old window was dragging goes back when the gesture has ended.
    fn tidy(&mut self, h: &Handle) {
        if self.ui.carry.as_ref().is_some_and(|c| c.load == Load::Old) {
            return;
        }
        self.hud.drag = None;
        self.hud.spinning = false;
        if self.hud.moving.is_some() || self.hud.resize.is_some() {
            self.close(h, true);
        }
    }

    // --- answers --------------------------------------------------------------
    /// Everything the player did comes through here, and only through here.
    pub(in crate::gate) fn touch(&mut self, h: &Handle, out: Out) {
        match out {
            Out::Touch(t) => self.touched(h, t),
            Out::Do(Does::Act(a)) => self.act(h, a),
            Out::Do(Does::Order(o)) => self.obey(h, o),
            Out::Refused(id, why) => {
                if !self.waits(h, id) {
                    self.note = why.into_owned();
                }
            }
            Out::Drop {
                load,
                onto,
                mods,
                count,
            } => self.dropped(
                h,
                Drop {
                    load,
                    onto,
                    mods,
                    count,
                },
            ),
            Out::Reply(then, reply) => {
                let picked = self.ui.picked.clone();
                self.bag_reply(h, then, reply, &picked);
            }
            // The game has its keys from the platform itself.
            Out::Key(_) => {}
        }
    }
    /// A thing can be off only because a step or a swing still plays. The
    /// click on it is then kept for a moment, as that of a key is.
    fn waits(&mut self, h: &Handle, id: Id) -> bool {
        let t = Touch {
            kind: Kind::Click(1),
            id,
            at: self.ui.gesture.at,
            mods: Mods::default(),
        };
        let wishes = self.with_screen(|g, s| hand::touch(g, s, &t));
        let wish = wishes
            .into_iter()
            .find(|w| matches!(w, Does::Act(a) if self.may_wait(*a)));
        if let Some(wish) = wish {
            self.does(h, wish);
        }
        wish.is_some()
    }
    /// Something carried was let go over a place that takes it.
    fn dropped(&mut self, h: &Handle, d: Drop) {
        let (picked, at) = (self.ui.picked.clone(), self.ui.gesture.at);
        let does = self.with_screen(|g, s| hand::drop(g, s, d.load, &picked, d.onto, at));
        match does {
            Some(does) => self.does(h, does),
            None => self.bag_drop(h, d, &picked, false),
        }
    }
    /// Lends what the screen remembers to `f`, together with the game.
    pub(in crate::gate) fn with_screen<T>(&mut self, f: impl FnOnce(&Gate, &mut State) -> T) -> T {
        let mut screen = std::mem::take(&mut self.ui.screen);
        let out = f(self, &mut screen);
        self.ui.screen = screen;
        out
    }
    /// What a part of the screen wants to happen.
    pub(in crate::gate) fn does(&mut self, h: &Handle, does: Does) {
        #[cfg(test)]
        self.ui.wire.log.push(does);
        match does {
            // A hasty second press ends no second turn.
            Does::Act(Action::End) if self.end_pressed() => {}
            Does::Act(a) => self.act(h, a),
            Does::Order(o) => self.order(h, o),
        }
    }
    /// A command of the interface, from a key or a button.
    pub(in crate::gate) fn order(&mut self, h: &Handle, order: Order) {
        for out in self.with_ui(|ui, game| {
            let mut out = Vec::new();
            ui.run(Does::Order(order), ui.wire.now, game, &mut out);
            out
        }) {
            self.touch(h, out);
        }
    }
    /// What the windows themselves cannot do with a command.
    fn obey(&mut self, h: &Handle, order: Order) {
        self.open_older(h, order);
    }
    fn touched(&mut self, h: &Handle, t: Touch) {
        if matches!(t.id, Id::World | Id::Act(_)) {
            self.outside(h, t);
            return;
        }
        for does in self.with_screen(|g, s| hand::touch(g, s, &t)) {
            self.does(h, does);
        }
    }
    /// The old half of the controls knows only buttons that go down and up.
    pub(super) fn old_touch(&mut self, h: &Handle, t: Touch) {
        let left = |down| MouseEventKind::Button(MouseButton::Left, down);
        match t.kind {
            Kind::Click(_) => {
                self.old_pointer(h, t.at, left(true));
                self.old_pointer(h, t.at, left(false));
            }
            Kind::Lift => {
                let from = self.ui.gesture.hold().map_or(t.at, |h| h.at);
                self.old_pointer(h, from, left(true));
            }
            Kind::Drop => self.old_pointer(h, t.at, left(false)),
            Kind::Menu => {
                let right = MouseEventKind::Button(MouseButton::Right, true);
                self.old_pointer(h, t.at, right);
            }
            Kind::Wheel(steps) => {
                let turn = (steps * 120.).round() as i32;
                self.old_pointer(h, t.at, MouseEventKind::Wheel(turn));
            }
            Kind::Press | Kind::Carry | Kind::Cancel => {}
        }
    }
    /// It counts in units of the interface. The exact place stays known.
    fn old_pointer(&mut self, h: &Handle, at: Point, kind: MouseEventKind) {
        let cell = self.hud.old_units(at);
        let mouse = std::mem::replace(&mut self.hud.mouse, at);
        self.pointer(h, cell, kind);
        self.hud.mouse = mouse;
    }
}

#[cfg(test)]
mod tests;
