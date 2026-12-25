//! Exercise the actual tactical input loop with a pinned clock, isolated
//! levels and no save writes. Check the lens drawn after every input frame.
use super::*;
use vtm_game::camera::{
    CameraWorld, NEAR,
    pose::{add, length, scale, sub},
};

pub(super) const TICKS: u32 = 99;
#[derive(Default)]
pub(super) struct Check {
    start: Option<(f32, f32)>,
    pub(super) index: usize,
    /// A picture after every step, to see what flickers while the lens moves.
    every: bool,
    moved: f32,
    turned: f32,
    zoomed: f32,
}

impl Check {
    pub(super) fn new(every: bool) -> Self {
        Self {
            every,
            ..Self::default()
        }
    }
    pub(super) fn orbited(&self) -> bool {
        self.turned >= 120. && self.zoomed >= 0.24
    }
    pub(super) fn next(&mut self) {
        *self = Self {
            index: self.index + 1,
            ..Self::new(self.every)
        };
    }
    pub(super) fn step(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        if g.lab.preview || g.saves.is_some() || g.startup || g.cinematic() {
            return Err(format!(
                "Expected live tactical camera at {t} in {:?}",
                g.lab.place
            ));
        }
        let key = |input: &mut Input, dik, down| input.inject(Injection::Key { dik, down }, t);
        let drag = |input: &mut Input, down| {
            input.inject(
                Injection::MouseButton {
                    button: MouseButton::Middle,
                    down,
                },
                t,
            )
        };
        match t {
            2 => park(g, input, (605, 252), t),
            4 => key(input, Dik::W, true),
            11 => key(input, Dik::D, true),
            24 => {
                key(input, Dik::W, false);
                key(input, Dik::D, false);
                drag(input, true);
            }
            25..=56 => {
                input.inject(
                    Injection::MouseMotion {
                        dx: -48,
                        dy: if t < 41 { 22 } else { -24 },
                    },
                    t,
                );
                if matches!(t, 26 | 42 | 54) {
                    input.inject(
                        Injection::Wheel {
                            notches: if t == 42 { -12 } else { 8 },
                        },
                        t,
                    );
                }
            }
            57 => {
                drag(input, false);
                key(input, Dik::Q, true);
                key(input, Dik::S, true);
            }
            64 => {
                key(input, Dik::S, false);
                key(input, Dik::A, true);
            }
            77 => {
                key(input, Dik::Q, false);
                key(input, Dik::A, false);
                key(input, Dik::E, true);
            }
            83 => {
                key(input, Dik::E, false);
                press(input, Dik::HOME, t);
            }
            88 => press(input, Dik::O, t),
            90 => input.inject(Injection::Wheel { notches: -12 }, t),
            _ => {}
        }
        if t == 23 && g.hud.anchor.is_none() {
            return Err("WASD failed to detach".into());
        }
        if t > 85 && g.hud.anchor.is_some() {
            return Err("Home did not return to the hero".into());
        }
        if let Some(q) = g.hud.anchor {
            self.moved = self.moved.max(distance(g.hero().at, q));
        }
        Ok((self.every || matches!(t, 3 | 23 | 37 | 53 | 76 | 98))
            .then(|| format!("camera-{:02}-{t:02}", self.index)))
    }

    pub(super) fn verify(&mut self, handle: &Handle, g: &Gate, t: u32) -> Result<(), String> {
        self.observe(handle, g, t)?;
        let id = self.index;
        if t == TICKS - 1 {
            println!(
                "Tactical camera {id} {:?}: {TICKS} frames. Pan {:.1}, orbit {:.1}, zoom {:.2}, Home OK",
                g.lab.place, self.moved, self.turned, self.zoomed
            );
            if !self.orbited() || self.moved < 1. {
                return Err(format!("Input coverage missing at {id}"));
            }
        }

        Ok(())
    }

    pub(super) fn observe(&mut self, handle: &Handle, g: &Gate, t: u32) -> Result<(), String> {
        let id = self.index;
        let inspect = |camera: &mut vtm_game::camera::Camera,
                       world: &crate::game::View<'_>|
         -> Result<(), String> {
            let space = world
                .tactical_space()
                .ok_or("Missing tactical collision mesh")?;
            let eye = camera.eye();
            if let Some(focus) = camera.tactical_focus() {
                let arm = length(sub(eye, focus));
                if !eye.iter().all(|v| v.is_finite())
                    || !focus.iter().all(|v| v.is_finite())
                    || (arm - camera.follow().dist).abs() > 0.05
                    || space
                        .level
                        .start_sector(None, focus.map(f64::from))
                        .is_none()
                {
                    return Err(format!(
                        "Invalid tactical focus {id}/{t} {focus:?} eye {eye:?} arm {arm} distance {} sector {:?}",
                        camera.follow().dist,
                        space.level.start_sector(None, focus.map(f64::from))
                    ));
                }
            } else {
                if !eye.iter().all(|v| v.is_finite())
                    || space.level.start_sector(None, eye.map(f64::from)).is_none()
                {
                    return Err(format!("Camera outside {id} at {t}: {eye:?}"));
                }
                if !space.walls.clear(eye, camera.lens_radius() - 0.05) {
                    return Err(format!("Lens touches a wall in {id} at {t} from {eye:?}"));
                }
                let b = camera.basis();
                let (w, h) = g.target_size();
                let hw = NEAR * (camera.fov() * 0.5).to_radians().tan();
                let hh = hw * (h as f32 / w as f32);
                for x in [-hw, 0., hw] {
                    for y in [-hh, 0., hh] {
                        let p = add(
                            add(eye, scale(b.forward, NEAR)),
                            add(scale(b.right, x), scale(b.up, y)),
                        );
                        if length(sub(p, space.limit(eye, p, 0.05))) > 0.06 {
                            return Err(format!(
                                "Near plane outside {id} at {t}: {eye:?} towards {p:?}"
                            ));
                        }
                    }
                }
            }
            let f = camera.follow();
            let (yaw, zoom) = *self.start.get_or_insert((f.yaw, f.scale));
            let dyaw = (f.yaw - yaw).rem_euclid(360.);
            self.turned = self.turned.max(dyaw.min(360. - dyaw));
            self.zoomed = self.zoomed.max((zoom - f.scale).abs());
            Ok(())
        };
        handle.camera(inspect).ok_or("Missing camera")?
    }
}
