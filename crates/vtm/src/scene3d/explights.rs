//! The dynamic light of an explosion driven by its script (`combat` §11.1: `DYNAON`, `DYNAOFF`,
//! `DYNAINTENSITY`, `DYNACOLOR`, "instant or ramped over the given ms"; `animation` §11 "Value tweens":
//! the light's intensity or colour moves linearly to the target over that many milliseconds of game time and snaps to
//! the target when the time is over; `world` §9.3 for the light itself).
//!
//! The light the explosion's template gives is the starting point: a command changes its
//! base intensity or colour; reach, falloff factor, style, bone and splat material stay the template's. A light whose
//! explosion ran `DYNAOFF` is not drawn until a `DYNAON`. A command in the mode `GAUSS` has no effect at all (rev 23
//! §11.1, Q1053: nothing is set, no change is started, a running `RAMP` goes on). An explosion without a template light
//! has none: `DYNAON` makes no light and the other light commands do nothing.

use std::collections::HashMap;

use vtm_formats::ent::explosions::{Command, Mode, Op};

use super::TemplateLight;

/// A value moving linearly from `from` to `to` over `dur_ms` of game time from `start_ms`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    from: f32,
    to: f32,
    start_ms: u64,
    dur_ms: u64,
}

impl Tween {
    fn fixed(v: f32) -> Tween {
        Tween {
            from: v,
            to: v,
            start_ms: 0,
            dur_ms: 0,
        }
    }

    /// The value at game time `now_ms` (snapped to the target once the time is over).
    pub fn value(&self, now_ms: u64) -> f32 {
        let t = now_ms.saturating_sub(self.start_ms);
        if self.dur_ms == 0 || t >= self.dur_ms {
            return self.to;
        }
        let f = t as f32 / self.dur_ms as f32;
        self.from + (self.to - self.from) * f
    }

    /// A new target from the value at `now_ms`, reached after `dur_ms` (at once for 0).
    fn retarget(&mut self, to: f32, now_ms: u64, dur_ms: u64) {
        *self = Tween {
            from: self.value(now_ms),
            to,
            start_ms: now_ms,
            dur_ms,
        };
    }
}

/// The script state of one explosion's light.
#[derive(Clone, Debug, PartialEq)]
pub struct ExpLight {
    pub on: bool,
    pub intensity: Tween,
    pub colour: [Tween; 3],
}

impl ExpLight {
    pub(crate) fn of_template(l: &TemplateLight) -> ExpLight {
        ExpLight {
            on: true,
            intensity: Tween::fixed(l.base),
            colour: l.colour.map(Tween::fixed),
        }
    }

    /// Runs one light command at game time `now_ms`; other operations are not the light's.
    pub fn command(&mut self, op: &Op, now_ms: u64) {
        let dur = |mode: &Mode, time: i32| match mode {
            Mode::Instant => Some(0),
            Mode::Ramp => Some(u64::from(time.unsigned_abs())),
            // Rev 23: `GAUSS` does nothing.
            Mode::Gauss => None,
        };
        match op {
            Op::DynaOn => self.on = true,
            Op::DynaOff => self.on = false,
            Op::DynaIntensity {
                mode, value, time, ..
            } => {
                if let Some(d) = dur(mode, *time) {
                    self.intensity.retarget(*value, now_ms, d);
                }
            }
            Op::DynaColor { mode, rgb, time } => {
                if let Some(d) = dur(mode, *time) {
                    for (c, v) in self.colour.iter_mut().zip(rgb) {
                        c.retarget(*v, now_ms, d);
                    }
                }
            }
            _ => {}
        }
    }

    /// The light as the frame at game time `now_ms` draws it: the template light with the commands' intensity and
    /// colour; `None` while switched off.
    pub(crate) fn apply(&self, mut l: TemplateLight, now_ms: u64) -> Option<TemplateLight> {
        if !self.on {
            return None;
        }
        l.base = self.intensity.value(now_ms);
        l.colour = std::array::from_fn(|k| self.colour[k].value(now_ms));
        Some(l)
    }
}

/// The explosions' light states of the running location, by thing index (world order).
pub type ExpLights = HashMap<usize, ExpLight>;

/// Whether an explosion command belongs to the light.
pub fn is_light_command(c: &Command) -> bool {
    matches!(
        c.op,
        Op::DynaOn | Op::DynaOff | Op::DynaIntensity { .. } | Op::DynaColor { .. }
    )
}

impl crate::live::Handle {
    /// The light commands of explosion `e`, from the explosion's script run; other commands
    /// are ignored here. Called by the combat world's `explosion_command`.
    pub fn explosion_light_command(&self, e: i32, c: &Command) {
        if !is_light_command(c) {
            return;
        }
        self.run(|run, _| {
            let ti = run.index_of(e)?;
            let now = run.scene.game_ms;
            let light = match run.scene.exp_lights.get_mut(&ti) {
                Some(l) => l,
                None => {
                    let t = super::template_light(&run.world.things[ti].modifiers, None)?;
                    run.scene
                        .exp_lights
                        .entry(ti)
                        .or_insert(ExpLight::of_template(&t))
                }
            };
            light.command(&c.op, now);
            Some(())
        });
    }
}
