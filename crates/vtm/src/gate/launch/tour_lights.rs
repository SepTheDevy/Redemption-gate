//! Exercise the real preview, including travel through the map selector.
//! Every camera can be compared at the same pose without loading a save.
use super::*;
use lighting::{Edit, STOPS};
pub(super) struct Tour {
    pub(super) stops: Vec<usize>,
    districts: Vec<u8>,
    visits: Option<views::Views>,
    magic: Option<spells::Show>,
    index: usize,
    detailed: bool,
    weather: bool,
    ray: bool,
    pub(super) rt_step: Option<u32>,
    benchmark: bool,
    ao_bench: bool,
    ao_off: bool,
    sequence: bool,
    timer: Option<std::time::Instant>,
    sums: render::perf::StepSums,
}
/// The fixed cameras: a street and a room of every era, by chronicle index. Old Town and the Four Stags in Prague,
/// Inner Stadt and the Orsi mansion in Vienna, the siege and Vysehrad on the return, West London and the Club
/// Tenebrae, Uptown and the Barclay lobby in New York.
const FIXED: [u8; 10] = [12, 14, 41, 54, 64, 74, 78, 91, 94, 113];
/// Pairs of 80 frames with the original and the new light.
const BENCH_FRAMES: u32 = 640;

impl Tour {
    pub(super) fn read(args: &[String]) -> Result<Option<Self>, String> {
        if !args
            .iter()
            .any(|a| a == "--lighting-tour" || a == "--world-lighting" || a == "--camera-test")
        {
            return Ok(None);
        }
        // A list of views reads the places itself.
        let magic = spells::Show::read(args)?;
        let visits = if magic.is_none() {
            views::Views::read(args)?
        } else {
            None
        };
        let mut districts = Vec::new();
        if let Some(i) = args.iter().position(|a| a == "--districts")
            && visits.is_none()
            && magic.is_none()
        {
            if !args
                .iter()
                .any(|a| matches!(a.as_str(), "--lighting-tour" | "--camera-test"))
                || args.iter().any(|a| a == "--rooms")
            {
                return Err(
                    "Use --districts with --lighting-tour or --camera-test, without --rooms."
                        .into(),
                );
            }
            let ids = args
                .get(i + 1)
                .ok_or("Pass all or a list of chronicle indices")?;
            let known = |id| prague::Room::Place(id).name() != "Unknown";
            districts = if ids == "all" {
                (0..=u8::MAX).filter(|&v| known(v)).collect()
            } else if ids == "fixed" {
                FIXED.to_vec()
            } else {
                ids.split(',')
                    .map(|s| {
                        s.parse()
                            .ok()
                            .filter(|&v| known(v))
                            .ok_or_else(|| format!("Unknown location {s}"))
                    })
                    .collect::<Result<_, _>>()?
            };
        }
        let stops = if let Some(i) = args.iter().position(|a| a == "--rooms") {
            let list = args
                .get(i + 1)
                .ok_or("Pass a list of zero-based room numbers.")?;
            list.split(',')
                .map(|v| {
                    v.parse()
                        .ok()
                        .filter(|n: &usize| *n < STOPS.len())
                        .ok_or_else(|| format!("Unknown room {v}"))
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            let mut list = (0..STOPS.len()).collect::<Vec<_>>();
            if args.iter().any(|a| a == "--world-lighting") {
                list.rotate_left(
                    STOPS
                        .iter()
                        .position(|p| {
                            *p == if args.iter().any(|a| a == "--skyline") {
                                lighting::Place::OldTown
                            } else {
                                lighting::Place::Smithy
                            }
                        })
                        .unwrap(),
                );
            }
            list
        };
        let rt_step = if let Some(i) = args.iter().position(|a| a == "--test-rt-step") {
            let step = args
                .get(i + 1)
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|s| (1..=4).contains(s))
                .ok_or("Pass a ray tracing step from 1 to 4.")?;
            if !args.iter().any(|a| a == "--ray-test") {
                return Err("Use --ray-test with --test-rt-step.".into());
            }
            Some(step)
        } else {
            None
        };
        if args.iter().any(|a| a == "--ao-off") && args.iter().any(|a| a == "--ao-bench") {
            return Err("Choose --ao-off for captures or --ao-bench for timings.".into());
        }
        Ok(Some(Self {
            rt_step,
            stops,
            districts,
            visits,
            magic,
            index: 0,
            detailed: args.iter().any(|a| a == "--all-views"),
            weather: args.iter().any(|a| a == "--weather-test"),
            ray: args.iter().any(|a| a == "--ray-test"),
            benchmark: args
                .iter()
                .any(|a| a == "--lighting-bench" || a == "--ao-bench"),
            ao_bench: args.iter().any(|a| a == "--ao-bench"),
            ao_off: args.iter().any(|a| a == "--ao-off"),
            sequence: args.iter().any(|a| a == "--air-sequence"),
            timer: None,
            sums: Default::default(),
        }))
    }
    /// Whether spells are cast on the way, which need a finer step of time.
    pub(super) fn magic(&self) -> bool {
        self.magic.is_some()
    }
    /// A line about the picture that was just drawn, if it belongs to a list of views.
    pub(super) fn report(&self, h: &Handle, g: &Gate) -> Option<String> {
        self.visits.as_ref()?.report(h, g)
    }
    fn views(&self, p: lighting::Place) -> u32 {
        if self.weather && p.prague_day() {
            5
        } else if self.detailed {
            4
        } else {
            1
        }
    }
    pub(super) fn stop(&self, n: usize) -> Option<Campaign> {
        if let Some(s) = &self.magic {
            s.stop(n)
        } else if let Some(v) = &self.visits {
            v.stop(n)
        } else if self.districts.is_empty() {
            self.stops.get(n).map(|&i| lighting::visit(STOPS[i]))
        } else {
            self.districts.get(n).copied().map(Self::district)
        }
    }
    pub(super) fn first(&self) -> Campaign {
        self.stop(0).expect("a tour always has a stop")
    }
    // Detached preview only. Use the actual chapter geometry, entry point,
    // map actors and camera collision, without reading or writing a slot.
    fn district(id: u8) -> Campaign {
        Campaign::default().enter(prague::Room::Place(id), 0)
    }
    fn bench(&mut self, g: &Gate, input: &mut Input, t: u32, start: u32) -> Option<u32> {
        let name = g.lab.place.name();
        // Use the same frozen scene and resolution for both passes. Skip
        // warm-up, GPU readback, file IO, clicks and map loading in the timer.
        if self.benchmark && t >= start {
            let frame = t - start;
            if frame < BENCH_FRAMES {
                match frame % 80 {
                    0 => input.inject(
                        Injection::Key {
                            dik: if self.ao_bench { Dik::O } else { Dik::SPACE },
                            down: (frame / 80).is_multiple_of(2),
                        },
                        t,
                    ),
                    12 => {
                        // The single steps cost a little themselves: the last pair runs without them.
                        render::marks::wait();
                        render::marks::ON.store(
                            frame < BENCH_FRAMES - 160,
                            std::sync::atomic::Ordering::Relaxed,
                        );
                        render::marks::FRAME.store(12, std::sync::atomic::Ordering::Relaxed);
                        render::perf::set_timing(true);
                        self.sums = Default::default();
                        self.timer = Some(std::time::Instant::now());
                    }
                    76 => {
                        self.sums.add(&render::perf::take_frame());
                        let clock = self.timer.take().unwrap();
                        let hand = clock.elapsed().as_secs_f64() * 1000. / 64.;
                        render::marks::wait();
                        let took = clock.elapsed().as_secs_f64() * 1000. / 64.;
                        render::perf::set_timing(false);
                        let split = render::perf::Step::ALL
                            .iter()
                            .map(|s| format!("\"{}\":{:.3}", s.name(), self.sums.mean_ms(*s)))
                            .collect::<Vec<_>>()
                            .join(",");
                        println!(
                            "Bench {{\"place\":\"{name}\",\"look\":\"{}\",\"size\":\"{:?}\",\"marks\":{},\"frame\":{took:.3},\"processor\":{hand:.3},\"split\":{{{split}}}}}",
                            if self.ao_bench {
                                if g.lab.bypass_occlusion {
                                    "ao-off"
                                } else {
                                    "ao-on"
                                }
                            } else if g.lab.compare {
                                "original"
                            } else {
                                "atmosphere"
                            },
                            g.target_size(),
                            frame < BENCH_FRAMES - 160
                        );
                        render::marks::report();
                    }
                    f @ 13..=75 => {
                        render::marks::FRAME.store(f, std::sync::atomic::Ordering::Relaxed);
                        self.sums.add(&render::perf::take_frame());
                    }
                    _ => {}
                }
                return None;
            }
            Some(t - BENCH_FRAMES)
        } else {
            Some(t)
        }
    }
    fn capture_district(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        let id = self.districts[self.index];
        if g.campaign.journey.room != prague::Room::Place(id)
            || !g.lab.available()
            || Some(g.lab.place)
                != lighting::Place::named_level(crate::gate::chronicle::location(id).1)
        {
            return Err(format!("Missing lighting preview for location {id}"));
        }
        let views = if self.detailed { 3 } else { 1 };
        // Exercise the new catalogue through the real keyboard and click
        // paths once per detailed run, including page changes in both directions.
        let t = if self.detailed && self.index == 0 {
            match t {
                0..=6 => return Ok(None),
                7 => return Ok(Some(format!("district-{id:03}-panel"))),
                8 => {
                    press(input, Dik::M, t);
                    return Ok(None);
                }
                9 => {
                    position(g, Action::Light(Edit::Chapter(id)))?;
                    return Ok(Some(format!("district-{id:03}-places")));
                }
                10 => {
                    click_action(g, input, Action::Light(Edit::Page(-1)), t)?;
                    return Ok(None);
                }
                11 => {
                    click_action(g, input, Action::Light(Edit::Page(1)), t)?;
                    return Ok(None);
                }
                12 => {
                    position(g, Action::Light(Edit::Chapter(id)))?;
                    press(input, Dik::M, t);
                    return Ok(None);
                }
                _ => t - 13,
            }
        } else {
            t
        };
        if t == 1 {
            if !g.lab.hidden {
                g.light_edit(Edit::Hide);
            }
            g.light_edit(Edit::View(0));
            if !g.look().enabled {
                g.light_edit(Edit::Original);
            }
        }
        if t == 4 {
            if self.ray
                && (!g.display.rt_available
                    || g.display.rt_drawn != g.ray_tracing()
                    || g.ray_tracing() == 0)
            {
                return Err(format!("Ray tracing failed at {id}"));
            }
            if self.ao_off {
                input.inject(
                    Injection::Key {
                        dik: Dik::O,
                        down: true,
                    },
                    t,
                );
            }
        }
        let Some(t) = self.bench(g, input, t, 5) else {
            return Ok(None);
        };
        if t < 6 {
            return Ok(None);
        }
        let view = (t - 6) / 5;
        if view >= views {
            self.index += 1;
            if let Some(&next) = self.districts.get(self.index) {
                g.light_edit(Edit::Chapter(next));
            } else {
                g.light_edit(Edit::Close);
            }
            return Ok(None);
        }
        let label = |mode| Ok(Some(format!("district-{id:03}-{view}-{mode}")));
        match (t - 6) % 5 {
            0 if !g.lab.compare && g.lit_world() => return label("lit"),
            1 => input.inject(
                Injection::Key {
                    dik: Dik::SPACE,
                    down: true,
                },
                t,
            ),
            2 if g.lab.compare && !g.lit_world() => return label("original"),
            0 | 2 => {
                return Err(format!(
                    "Compare switch failed at location {id} view {view}"
                ));
            }
            3 => {
                input.inject(
                    Injection::Key {
                        dik: Dik::SPACE,
                        down: false,
                    },
                    t,
                );
                g.light_edit(Edit::View(view as usize + 1));
            }
            _ => {}
        }
        Ok(None)
    }
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        dir: &Path,
    ) -> Result<Option<String>, String> {
        if g.saves.is_some() || !g.lab.dedicated || !g.lab.preview {
            return Err("Expected detached lighting editor".into());
        }
        if let Some(mut show) = self.magic.take() {
            let picture = if self.benchmark {
                show.keep_casting(g, t);
                match self.bench(g, input, t, spells::SETTLE) {
                    Some(t) if t >= spells::SETTLE => {
                        show.travel(g);
                        Ok(None)
                    }
                    _ => Ok(None),
                }
            } else {
                show.step(g, t)
            };
            self.magic = Some(show);
            return picture;
        }
        if let Some(v) = &mut self.visits {
            return v.step(g, input, t);
        }
        if !self.districts.is_empty() {
            return self.capture_district(g, input, t);
        }
        let Some(&id) = self.stops.get(self.index) else {
            return Err("Editor did not close.".into());
        };
        let p = STOPS[id];
        let name = |s: &str| Ok(Some(format!("air-{id:02}-{s}")));
        let key = |input: &mut Input, k| press(input, k, t);
        let button = |input: &mut Input, a| click_action(g, input, Action::Light(a), t);
        let hold = |input: &mut Input, dik, down| input.inject(Injection::Key { dik, down }, t);
        let t = if self.sequence && t >= 14 {
            let frame = t - 14;
            if frame < 100 {
                // Capture uninterrupted animation, including a light switch
                // over a paused combatant, independently of wall-clock speed.
                if p.cave() && (frame == 26 || frame == 85) {
                    key(input, Dik::T);
                }
                return name(&format!("frame-{frame:03}"));
            }
            t - 100
        } else {
            t
        };
        let Some(t) = self.bench(g, input, t, 14) else {
            return Ok(None);
        };
        if t == 8 {
            if g.lab.profiles != lighting::Lab::load(Some(dir)).profiles {
                return Err("Per-level light preferences changed on travel".into());
            }
            if g.lab.place != p || g.lab.hidden || g.lab.locations || !g.look().enabled {
                return Err(format!(
                    "Expected {p:?}, got {:?} / {:?}",
                    g.lab.place,
                    g.look()
                ));
            }
            if self.ray
                && (!g.display.rt_available
                    || g.display.rt_drawn != g.ray_tracing()
                    || g.ray_tracing() == 0)
            {
                return Err("Ray tracing did not survive travel".into());
            }
            println!(
                "Review {id:02} {p:?} player {:?} at {:?}",
                g.hero().at,
                g.target_size()
            );
        }
        let count = self.views(p);
        let span = if count == 5 { 24 } else { 12 };
        if t == 9 {
            hold(input, Dik::O, self.ao_off);
            park(g, input, (121, 81), t);
            return name("panel");
        }
        if t >= 10 && t < 10 + count * span {
            let view = (t - 10) / span;
            match (t - 10) % span {
                0 => {
                    key(input, Dik(2 + view as u8));
                    key(input, Dik::H);
                }
                6 => {
                    hold(input, Dik::SPACE, true);
                    return name(&format!("{view}-before"));
                }
                7 => {
                    if view == 4 && position(g, Action::Light(Edit::View(4))).is_ok() {
                        return Err("The hidden skyline view still intercepts input.".into());
                    }
                    if !g.lab.compare || !g.lab.hidden {
                        return Err("Compare hotkey lost the view.".into());
                    }
                    if g.lab.bypass_occlusion != self.ao_off || g.lab.profiles.occlusion != 100 {
                        return Err("Occlusion comparison lost the world setting".into());
                    }
                    hold(input, Dik::SPACE, false);
                    return name(&format!("{view}"));
                }
                8 if p.cave() => {
                    key(input, Dik::T);
                    return name(&format!("{view}-torch"));
                }
                10 if p.cave() => key(input, Dik::T),
                11 => key(input, Dik::H),
                12 => button(input, Edit::Preset(0))?,
                13 | 18 => button(input, Edit::Hide)?,
                15 | 20 => {
                    let clear = (t - 10) % span == 15;
                    let look = g.look();
                    if !g.lab.hidden
                        || (look.cloud_cover, look.wetness)
                            != if clear { (18, 4) } else { (46, 78) }
                    {
                        return Err(format!("Weather preset did not reach {p:?} camera {view}"));
                    }
                    return name(&format!(
                        "{view}-{}",
                        if clear { "clear" } else { "golden" }
                    ));
                }
                16 | 21 => key(input, Dik::H),
                17 => button(input, Edit::Preset(2))?,
                22 => button(input, Edit::Preset(1))?,
                23 if g.look() != lighting::Look::for_place(p) => {
                    return Err("Failed to restore Natural weather".into());
                }
                _ => {}
            }
            return Ok(None);
        }
        if t >= 10 + count * span {
            match t - 10 - count * span {
                0 => {
                    hold(input, Dik::O, false);
                    button(input, Edit::Preset(2))?;
                }
                1 => {
                    button(input, Edit::Hide)?;
                    return name("mood");
                }
                2 => key(input, Dik::H),
                3 => button(input, Edit::Save)?,
                4 => {
                    let disk = lighting::Lab::load(Some(dir));
                    if !dir.join("lighting.json").is_file()
                        || g.lab.profiles != disk.profiles
                        || g.look() == lighting::Look::for_place(p)
                    {
                        return Err(format!("Failed to persist {p:?} lighting"));
                    }
                    button(input, Edit::Preset(0))?;
                }
                5 => button(input, Edit::Revert)?,
                6 => {
                    if g.lab.profiles != lighting::Lab::load(Some(dir)).profiles {
                        return Err(format!("{p:?} lost a saved preset on Revert"));
                    }
                    button(input, Edit::Preset(1))?;
                }
                7 => button(input, Edit::Save)?,
                8 => {
                    if g.look() != lighting::Look::for_place(p)
                        || g.lab.profiles != lighting::Lab::load(Some(dir)).profiles
                    {
                        return Err(format!("{p:?} natural lighting did not restore"));
                    }
                    saver::flush();
                    if dir.join("autosave.json").exists() || dir.join("quick.json").exists() {
                        return Err("Review wrote a campaign".into());
                    }
                    if self.index + 1 == self.stops.len() {
                        println!(
                            "Checked {} locations, {} views. No campaign writes.",
                            self.stops.len(),
                            self.stops
                                .iter()
                                .map(|&i| self.views(STOPS[i]))
                                .sum::<u32>()
                        );
                        button(input, Edit::Close)?;
                    } else if self.index % 3 == 1
                        && self.stops[self.index + 1] == (id + 1) % STOPS.len()
                    {
                        let shortcut = if self.index.is_multiple_of(2) {
                            Dik::NEXT
                        } else {
                            Dik::RBRACKET
                        };
                        self.index += 1;
                        key(input, shortcut);
                    } else if self.index % 3 == 1
                        && self.stops[self.index + 1] == (id + STOPS.len() - 1) % STOPS.len()
                    {
                        let shortcut = if self.index.is_multiple_of(2) {
                            Dik::PRIOR
                        } else {
                            Dik::LBRACKET
                        };
                        self.index += 1;
                        key(input, shortcut);
                    } else if self.index.is_multiple_of(2) {
                        key(input, Dik::M);
                        return name("places");
                    } else {
                        button(input, Edit::Locations)?;
                    }
                }
                9 => {
                    if !g.lab.locations {
                        return Err("Location list did not open".into());
                    }
                    self.index += 1;
                    button(input, Edit::Travel(self.stops[self.index]))?;
                }
                _ => return Err("Location change was lost.".into()),
            }
        }
        Ok(None)
    }
}

#[derive(Default)]
pub(super) struct Turn {
    saved: Option<Vec<u8>>,
    step: u32,
}
impl Turn {
    pub(super) fn active(&self, g: &Gate) -> bool {
        self.saved.is_some()
            || (g.panel == Panel::World && g.phase == Phase::React && g.lab.place.cave())
    }
    pub(super) fn finished(&self) -> bool {
        self.step == 21
    }
    pub(super) fn check(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        if self.finished() {
            return Ok(None);
        }
        let state = g.turn_snapshot()?;
        if self.saved.get_or_insert_with(|| state.clone()) != &state || g.lab.dedicated {
            return Err(format!(
                "Lighting changed a pending defense at step {}",
                self.step
            ));
        }
        let step = self.step;
        self.step += 1;
        let natural = lighting::Look::for_place(g.lab.place);
        let button = |input: &mut Input, a| click_action(g, input, Action::Light(a), t);
        let key = |input: &mut Input, k| press(input, k, t);
        match step {
            0 => key(input, Dik::F7),
            1 if g.lab.preview && g.lit_world() => button(input, Edit::Preset(2))?,
            2 if g.lab.preview && g.look() != natural => button(input, Edit::Original)?,
            3 if !g.lit_world() => key(input, Dik::ESCAPE),
            4 if !g.lab.preview && g.look() == natural => key(input, Dik::F7),
            5 if g.lab.preview => {
                let (x, y) = along(g, Action::Light(Edit::Row(lighting::AO)), 30)?;
                click(input, x, y, t);
            }
            6 if (1..100).contains(&g.lab.profiles.occlusion) && g.look() == natural => {
                button(input, Edit::Save)?
            }
            7 if g.lab.profiles == lighting::Lab::load(g.saves.as_deref()).profiles => {
                button(input, Edit::Hide)?
            }
            8 if g.lab.hidden => input.inject(
                Injection::Key {
                    dik: Dik::O,
                    down: true,
                },
                t,
            ),
            9 if g.lab.hidden && g.lab.occlusion() == 0. && g.lit_world() => {
                input.inject(
                    Injection::Key {
                        dik: Dik::O,
                        down: false,
                    },
                    t,
                );
            }
            10 if g.lab.occlusion() > 0. && g.lab.occlusion() < 1. => key(input, Dik::H),
            11 if !g.lab.hidden => {
                let (x, y) = position(g, Action::Light(Edit::Row(lighting::AO)))?;
                input.inject(Injection::MouseMove { x, y }, t);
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
            12 if g.lab.profiles.occlusion == 100 => button(input, Edit::Revert)?,
            13 if g.lab.profiles.occlusion < 100 => key(input, Dik::RIGHT),
            14 if g.lab.profiles != lighting::Lab::load(g.saves.as_deref()).profiles => {
                button(input, Edit::Close)?
            }
            15 if !g.lab.preview
                && g.lit_world()
                && g.lab.profiles == lighting::Lab::load(g.saves.as_deref()).profiles =>
            {
                key(input, Dik::F7)
            }
            16 if g.lab.preview && g.lab.occlusion() > 0. && g.lab.occlusion() < 1. => {
                button(input, Edit::Row(lighting::AO))?
            }
            17 if g.lab.profiles.occlusion == 100 => button(input, Edit::Save)?,
            18 if g.lab.profiles == lighting::Lab::load(g.saves.as_deref()).profiles => {
                button(input, Edit::Close)?
            }
            19 if !g.lab.preview && g.lit_world() && g.lab.occlusion() == 1. => (),
            20 if !g.lab.preview && g.phase == Phase::React => {
                println!("F7 preserved the same incoming attack, turn, inventory and dice stream.");
                println!(
                    "Checked global occlusion, hold O, reset, save, revert, discard and reopen during defense."
                );
                return Ok(None);
            }
            _ => {
                return Err(format!(
                    "Unexpected in-game light editor state at {step}, AO {}%",
                    g.lab.profiles.occlusion
                ));
            }
        }
        Ok(Some(format!("light-defense-{step}")))
    }
}
