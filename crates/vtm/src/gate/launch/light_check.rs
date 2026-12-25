//! Captures from the actual room, with real input and disposable settings.
//! Keep original and enhanced exposures one tick apart at the same camera.
use super::*;
use lighting::Edit::*;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Check {
    start: Option<Instant>,
    day_done: bool,
    pub(super) benchmark: bool,
    pub(super) ray: bool,
}
impl Check {
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        dir: &Path,
    ) -> Result<Option<String>, String> {
        if g.saves.is_some() || !g.lab.dedicated || !g.lab.preview || !g.lab.available() {
            return Err("Review must load real glazing without a campaign writer".into());
        }
        let night = g.campaign.journey.room == prague::Room::Night;
        let name = if night { "night" } else { "day" };
        let snap = |tag: &str| Ok(Some(format!("light-{name}-{tag}")));
        let key = |input: &mut Input, k| press(input, k, t);
        let button = |input: &mut Input, a| click_action(g, input, Action::Light(a), t);
        let compare = |input: &mut Input, down| {
            input.inject(
                Injection::Key {
                    dik: Dik::SPACE,
                    down,
                },
                t,
            )
        };
        let default = lighting::Look::natural(night);
        if t == 8 && (self.day_done != night || g.look() != default || g.lab.compare) {
            return Err(format!("Unexpected room or settings {name} {:?}", g.look()));
        }
        let expected = if night { 99 } else { 100 };
        if t == 8 && g.lab.profiles.occlusion != expected {
            return Err("Global occlusion changed on switching rooms".into());
        }
        if t == 9
            && self.ray
            && (!g.display.rt_available
                || g.display.rt_drawn != g.ray_tracing()
                || g.ray_tracing() == 0)
        {
            return Err(format!(
                "Lighting preview RT unavailable {}, drawn {}",
                g.display.rt_available, g.display.rt_drawn
            ));
        }
        if self.benchmark && t >= 20 {
            let j = t - 20;
            if j < 320 {
                match j % 80 {
                    0 => compare(input, (j / 80).is_multiple_of(2)),
                    12 => self.start = Some(Instant::now()),
                    76 => {
                        let took = self.start.take().unwrap().elapsed().as_secs_f64() * 1000. / 64.;
                        println!(
                            "{name} {} 64 frames at {:?} averaged {took:.2} ms",
                            if g.lab.compare {
                                "original"
                            } else {
                                "volumetric"
                            },
                            g.target_size()
                        );
                    }
                    _ => {}
                }
                return Ok(None);
            }
        }
        let step = if self.benchmark && t >= 340 {
            t - 320
        } else {
            t
        };
        match step {
            10 => {
                park(g, input, (170, 65), t);
                return snap("panel");
            }
            11 => button(input, Hide)?,
            12 => {
                if !g.lab.hidden || !g.hud.zones.is_empty() {
                    return Err("Hidden panel still takes input".into());
                }
            }
            13 | 16 | 18 => key(input, Dik::H),
            14 | 17 => button(input, Dust)?,
            15 => {
                if g.look().dust == default.dust {
                    return Err("Dust toggle missed".into());
                }
                key(input, Dik::H);
                return snap("no-dust");
            }
            19 if g.look() != default => {
                return Err("Dust toggle did not restore the preset".into());
            }
            20 => {
                compare(input, true);
                return snap("original");
            }
            21 => {
                if !g.lab.compare {
                    return Err("Space did not restore original light".into());
                }
                compare(input, false);
                return snap("natural");
            }
            22 => key(input, Dik::H),
            23 => button(input, Preset(2))?,
            24 => {
                if g.look() == default {
                    return Err("Preset unchanged".into());
                }
                key(input, Dik::H);
                return snap("drama");
            }
            25 => key(input, Dik::H),
            26 => button(input, Preset(0))?,
            27 => {
                key(input, Dik::H);
                return snap("clear");
            }
            28 => key(input, Dik::H),
            29 => button(input, Preset(1))?,
            30 => button(input, View(1))?,
            31 => key(input, Dik::H),
            36 => {
                compare(input, true);
                return snap("bed-before");
            }
            37 => {
                compare(input, false);
                return snap("bed");
            }
            38 => {
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Middle,
                        down: true,
                    },
                    t,
                );
                input.inject(Injection::MouseMotion { dx: 64, dy: -26 }, t);
                input.inject(Injection::Wheel { notches: 1 }, t);
            }
            39 => {
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Middle,
                        down: false,
                    },
                    t,
                );
                return snap("orbit");
            }
            40 => key(input, Dik(4)),
            44 => {
                compare(input, true);
                return snap("hall-before");
            }
            45 => {
                compare(input, false);
                return snap("hall");
            }
            46 => key(input, Dik(5)),
            52 => {
                compare(input, true);
                return snap("above-before");
            }
            53 => {
                compare(input, false);
                return snap("above");
            }
            54 => key(input, Dik::H),
            55 => {
                button(input, Quality(0))?;
                return snap("low");
            }
            56 => {
                if g.look().quality != 0 {
                    return Err("Low quality inactive".into());
                }
                button(input, Quality(2))?;
                return snap("ultra");
            }
            57 => {
                if g.look().quality != 2 {
                    return Err("Ultra inactive".into());
                }
                button(input, Quality(1))?;
                return snap("high");
            }
            58 => {
                for i in 0..=lighting::AO {
                    position(g, Action::Light(Row(i)))?;
                }
                let (x, y) = along(g, Action::Light(Row(0)), 40)?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Left,
                        down: true,
                    },
                    t,
                );
            }
            59 => {
                if g.look().bearing >= 0 {
                    return Err("Slider press missed".into());
                }
                let (x, y) = along(g, Action::Light(Row(0)), 65)?;
                input.inject(Injection::MouseMove { x, y }, t);
            }
            60 => {
                if g.look().bearing <= 0 {
                    return Err("Slider drag missed".into());
                }
                input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Left,
                        down: false,
                    },
                    t,
                );
                key(input, Dik::H);
                return snap("angle");
            }
            61 => key(input, Dik::H),
            62 => {
                for down in [true, false] {
                    input.inject(
                        Injection::MouseButton {
                            button: MouseButton::Right,
                            down,
                        },
                        t,
                    );
                }
            }
            63 => {
                if g.look() != default {
                    return Err(format!("Right reset failed {:?}", g.look()));
                }
                button(input, Original)?;
            }
            64 => {
                if g.look().enabled {
                    return Err("Original toggle missed".into());
                }
                button(input, Original)?;
            }
            65 => {
                // Wrap upwards from bearing to the global occlusion slider.
                key(input, Dik::UP);
                key(input, Dik::LEFT);
                key(input, Dik::DOWN);
                key(input, Dik::DOWN);
                key(input, Dik::RIGHT);
            }
            66 => {
                if g.look().elevation != default.elevation + 1
                    || g.lab.profiles.occlusion != expected - 1
                {
                    return Err(format!("Keyboard nudge failed {:?}", g.look()));
                }
                button(input, Save)?;
            }
            67 => {
                let read = lighting::Lab::load(Some(dir)).profiles;
                if !dir.join("lighting.json").is_file()
                    || read != g.lab.profiles
                    || read.day.elevation != lighting::Look::natural(false).elevation + 1
                {
                    return Err("Day and night profile persistence failed".into());
                }
                button(input, Preset(0))?;
            }
            68 => button(input, Revert)?,
            69 => {
                if g.look().elevation != default.elevation + 1 {
                    return Err("Revert failed".into());
                }
                saver::flush();
                if dir.join("autosave.json").exists() || dir.join("quick.json").exists() {
                    return Err("Review wrote a campaign".into());
                }
                println!(
                    "Verified {name} views, hold comparison, presets, dust, quality, drag, reset, shared occlusion, arrow nudge, save and revert at {:?}.",
                    g.target_size()
                );
                if !night {
                    self.day_done = true;
                    button(input, View(0))?;
                } else {
                    button(input, Close)?;
                }
            }
            70 => button(input, Night(true))?,
            73.. => return Err("Room switch or exit was not handled".into()),
            _ => {}
        }
        Ok(None)
    }
}
