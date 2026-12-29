//! Held direction keys use the same floor, pace, probes and movement budget
//! as a click. A turn redirects the walk without starting a new alarm clock.
use super::*;

/// The camera can look almost straight down. Normalise in the floor plane
/// before mixing the axes so diagonal movement remains at 45 degrees.
fn heading([fwd, side]: [f32; 2], forward: Pos, right: Pos) -> [f32; 2] {
    let flat = |[x, y, _]: Pos| {
        let length = x.hypot(y).max(0.001);
        [x / length, y / length]
    };
    let [fx, fy] = flat(forward);
    let [rx, ry] = flat(right);
    flat([fx * fwd + rx * side, fy * fwd + ry * side, 0.])
}

/// Only set the saved starting angle when a room opens or the setting
/// changes. Manual tilt, zoom and the temporary overhead view keep their
/// own state. The normal tactical view applies its indoor/outdoor limits.
pub(super) fn tilt(last: &mut Option<(u64, u8)>, room: u64, setting: u8, current: f32) -> f32 {
    let before = last.replace((room, setting));
    if before == *last || setting == 0 && before.is_none_or(|(_, old)| old == 0) {
        return 0.;
    }
    let pitch = match setting {
        1 => 335.,
        2 => 315.,
        3 => 295.,
        4 => 280.,
        _ => 303.,
    };
    pitch - current
}

impl Gate {
    /// Ask for only a few steps. A distant click may take a long route round
    /// a wall. A direction should stop at the wall or slide along it instead.
    fn steps_ahead(&self, h: &Handle, [x, y]: [f32; 2]) -> Option<world::Way> {
        let at = self.hero().at;
        if self.map.faces.is_empty() || !self.movable() || self.stamina() <= 0.5 {
            return None;
        }
        for ahead in [2.4 * METRE, METRE, 0.4 * METRE] {
            let raw = [at[0] + x * ahead, at[1] + y * ahead, at[2]];
            let (_, to) = self.map.locate(raw);
            let along = (to[0] - at[0]) * x + (to[1] - at[1]) * y;
            if along < 0.5 || (to[2] - at[2]).abs() > along + 12. {
                continue;
            }
            let Some(way) = self.way(h, HERO, to, Goal::Steer) else {
                continue;
            };
            if nav::length(at, &way.route) <= 1.3 * distance(at, to) + 3.
                && way
                    .route
                    .iter()
                    .all(|p| (p[0] - at[0]) * x + (p[1] - at[1]) * y >= -1.)
            {
                return Some(way);
            }
        }
        None
    }

    fn steering(&self) -> bool {
        self.walk
            .as_ref()
            .is_some_and(|w| w.who == HERO && w.goal == Goal::Steer)
    }

    fn finish_steering(&mut self, h: &Handle) {
        if !self.steering() {
            return;
        }
        let at = self.hero().at;
        // The last partial step is already on screen. Finish it at exactly
        // that spot with the usual detection, cover and checkpoint checks.
        self.walk.as_mut().unwrap().redirect(at, Vec::new());
        self.walk_tick(h, 0);
    }

    pub(super) fn steer(&mut self, h: &Handle, input: &Input, runs: bool) {
        let previous = self.hud.world.steering.take();
        let walking = self.settings.taste.walking;
        if !walking && previous.is_none() {
            return;
        }
        let axes = self.keys.directions(input, walking, true);
        if axes == [0.; 2] {
            self.finish_steering(h);
            return;
        }
        let blocked = !runs
            || !matches!(self.phase, Phase::Explore | Phase::Player)
            || self.queue.waiting()
            || self.armed.is_some()
            || self.hud.world.power.is_some()
            || self.hud.world.chain.is_some()
            || self.hud.world.follow.is_some()
            || self.ui.windows.any()
            || self.ui.menu.is_some()
            || self.ui.carry.is_some()
            || self.keyboard_taken()
            || input.button_down(MouseButton::Left)
            || input.button_down(MouseButton::Right);
        // A click, an encounter or the end of a turn may already have
        // replaced this walk. Don't resume on a key held through that event.
        if blocked || previous.is_some() && !self.steering() {
            self.finish_steering(h);
            self.keys.release_directions(input);
            return;
        }
        let mut direction = heading(axes, [1., 0., 0.], [0., -1., 0.]);
        h.run(|r, _| {
            let basis = r.camera.basis();
            direction = heading(axes, basis.forward, basis.right);
        });
        if let Some(old) = previous
            && let Some(w) = &self.walk
            && old[0] * direction[0] + old[1] * direction[1] > 0.996
            && w.route
                .back()
                .is_some_and(|&p| distance(p, self.hero().at) > METRE)
        {
            self.hud.world.steering = Some(old);
            return;
        }
        if !self.steering() && !self.ready() {
            let ground = self
                .walk
                .as_ref()
                .is_some_and(|w| w.who == HERO && w.goal == Goal::Ground);
            if !ground || self.stop_player(h) {
                self.keys.release_directions(input);
                return;
            }
        }
        let Some(way) = self.steps_ahead(h, direction) else {
            self.finish_steering(h);
            self.keys.release_directions(input);
            return;
        };
        let at = self.hero().at;
        if self.steering() {
            let (route, tow) = self.tow(h, HERO, way.route);
            let w = self.walk.as_mut().unwrap();
            w.redirect(at, route);
            w.tow = tow;
        } else {
            if !self.set_out(h, HERO, way.route, Goal::Steer) {
                self.keys.release_directions(input);
                return;
            }
            if !self.hud.detached {
                self.hud.anchor = None;
            }
        }
        if let Some(i) = way.held {
            self.target = Some(i);
            self.note = self.in_the_way(i);
        }
        self.hud.world.steering = Some(direction);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vtm_platform::input::{Injection, InputConfig};

    fn game() -> (Gate, Handle, Input) {
        let mut g = Gate::new(0, Campaign::default(), None);
        g.map = nav::Map::rooms(&[(-1000., 1000., 1000.)], &[]);
        g.units.push(Unit::new(1, 0, Kind::Christof, [0.; 3], 0));
        g.hud.new_screen = true;
        let h = Handle(crate::live::Live::new(Default::default()));
        let input = Input::new(InputConfig {
            real_input: true,
            ..Default::default()
        });
        (g, h, input)
    }

    fn key(input: &mut Input, dik: Dik, down: bool) {
        input.inject(Injection::Key { dik, down }, 1000);
    }

    #[test]
    fn tilt_is_applied_once_and_only_manual_resets_restore_the_default() {
        let mut last = None;
        assert_eq!(tilt(&mut last, 1, 0, 332.), 0.);
        assert_eq!(tilt(&mut last, 1, 2, 332.), -17.);
        assert_eq!(tilt(&mut last, 1, 2, 308.), 0.);
        assert_eq!(tilt(&mut last, 2, 2, 308.), 7.);
        assert_eq!(tilt(&mut last, 2, 4, 325.), -45.);
        assert_eq!(tilt(&mut last, 2, 0, 280.), 23.);
        assert_eq!(tilt(&mut last, 3, 0, 318.), 0.);
    }

    #[test]
    fn turning_the_camera_turns_the_controls_even_overhead() {
        let d = heading([1., 1.], [0., 0.04, -0.999], [1., 0., 0.]);
        assert!((d[0] - d[1]).abs() < 0.001);
        assert!((d[0].hypot(d[1]) - 1.).abs() < 0.001);
        assert_eq!(heading([0., -1.], [1., 0., 0.], [0., -1., 0.]), [0., 1.]);
    }

    #[test]
    fn arrows_always_pan_and_walking_remains_opt_in() {
        let (mut g, h, mut input) = game();
        key(&mut input, Dik::W, true);
        g.steer(&h, &input, true);
        assert!(!g.steering());
        assert_eq!(g.keys.directions(&input, false, false), [1., 0.]);
        g.act(&h, Action::WalkKeys);
        assert!(g.settings.taste.walking);
        key(&mut input, Dik::LEFT, true);
        assert_eq!(g.keys.directions(&input, true, true), [1., 0.]);
        assert_eq!(g.keys.directions(&input, true, false), [0., -1.]);
        g.keys.update_modifier(Dik::LCONTROL, true);
        assert_eq!(g.keys.directions(&input, true, true), [0.; 2]);
    }

    #[test]
    fn a_keyboard_turn_keeps_partial_steps_and_release_stops_immediately() {
        let (mut g, h, mut input) = game();
        g.settings.taste.walking = true;
        key(&mut input, Dik::W, true);
        for _ in 0..20 {
            g.steer(&h, &input, true);
            assert!(g.steering());
            g.walk_tick(&h, 33);
        }
        let first = g.hero().at;
        assert!(first[0] > 2.4 * METRE && first[1] == 0.);
        let gone = g.hero().condition.moved;
        key(&mut input, Dik::W, false);
        key(&mut input, Dik::D, true);
        g.steer(&h, &input, true);
        g.walk_tick(&h, 17);
        let end = g.hero().at;
        assert!((first[0] - end[0]).abs() < 0.001 && end[1] < 0.);
        assert!((g.hero().condition.moved - gone - end[1].abs()).abs() < 0.001);
        key(&mut input, Dik::D, false);
        g.steer(&h, &input, true);
        assert!(g.walk.is_none());
        assert_eq!(g.hero().at, end);
        assert!((g.hero().condition.moved - gone - end[1].abs()).abs() < 0.001);
    }

    #[test]
    fn a_spent_turn_needs_a_new_key_press() {
        let (mut g, h, mut input) = game();
        g.settings.taste.walking = true;
        g.rules.stepping = true;
        g.remaining = 25.;
        key(&mut input, Dik::W, true);
        g.steer(&h, &input, true);
        g.walk_tick(&h, 100);
        assert!(g.walk.is_none());
        assert_eq!(g.hero().at, [25., 0., 0.]);
        assert_eq!(g.remaining, 0.);
        g.remaining = 200.;
        g.steer(&h, &input, true);
        g.steer(&h, &input, true);
        assert!(g.walk.is_none());
        key(&mut input, Dik::W, false);
        g.held_keys(&h, &input);
        key(&mut input, Dik::W, true);
        g.steer(&h, &input, true);
        assert!(g.steering());
    }

    #[test]
    fn a_mouse_order_or_menu_wins_until_the_key_comes_up() {
        let (mut g, h, mut input) = game();
        g.settings.taste.walking = true;
        key(&mut input, Dik::A, true);
        g.steer(&h, &input, true);
        g.walk_tick(&h, 17);
        g.steer(&h, &input, false);
        assert!(g.walk.is_none());
        g.steer(&h, &input, true);
        assert!(g.walk.is_none());
        key(&mut input, Dik::A, false);
        g.held_keys(&h, &input);
        key(&mut input, Dik::D, true);
        g.steer(&h, &input, true);
        assert!(g.steering());
        g.act(&h, Action::Move([150., 0., 0.]));
        g.steer(&h, &input, true);
        assert_eq!(g.walk.as_ref().unwrap().goal, Goal::Ground);
    }

    #[test]
    fn a_wall_never_turns_a_direction_into_a_detour() {
        let (mut g, h, _) = game();
        g.map = nav::Map::rooms(&[(-100., 0., 240.), (0., 100., 240.)], &[]);
        assert!(g.steps_ahead(&h, [1., 0.]).is_none());
        let way = g.steps_ahead(&h, [-1., 0.]).unwrap();
        assert_eq!(way.route.last().unwrap()[0], -100.);
    }
}
