//! Replay a short section of a chapter at 50 Hz with the regular renderer.
//! No save edits or jumps. Time play frames separately from GPU readbacks.
use super::*;
use std::time::{Duration, Instant};

pub(super) const STEP: u32 = 20;
const LENGTH: u32 = 250;

#[derive(Default)]
pub(super) struct Motion {
    room: u8,
    cue: String,
    active: bool,
    tick: u32,
    times: Vec<u128>,
    transfer: Option<Instant>,
    lens: camera::Check,
    moved: f32,
    last: Option<(prague::Room, Pos)>,
    lenses: u32,
    talking: u32,
    fighters: usize,
    subjects: [u32; 2],
    hidden: [u32; 2],
    lag: u32,
}

impl Motion {
    pub(super) fn read(args: &[String]) -> Result<Option<Self>, String> {
        let Some(n) = args.iter().position(|v| v == "--motion-test") else {
            return Ok(None);
        };
        let room = args
            .get(n + 1)
            .and_then(|v| v.parse().ok())
            .ok_or("Expected a location index")?;
        let cue = args.get(n + 2).ok_or("Expected a motion cue")?.clone();
        if !matches!(cue.as_str(), "walk" | "orbit" | "talk" | "fight" | "crowd")
            || !args.iter().any(|a| a == "--chapter-test")
        {
            return Err("Use a chapter with walk, orbit, talk, fight or crowd.".into());
        }
        Ok(Some(Self {
            room,
            cue,
            ..Self::default()
        }))
    }

    pub(super) fn begin(&mut self, g: &mut Gate) -> bool {
        use prague::Room::*;
        let here = match g.campaign.journey.room {
            Place(i) => i,
            OldTown => 2,
            Mines => 24 + g.campaign.floor,
            _ => 0,
        };
        if !self.active
            && here == self.room
            && match self.cue.as_str() {
                "talk" => g
                    .story
                    .talk
                    .as_ref()
                    .is_some_and(|t| t.voiced && !t.waiting),
                "orbit" => {
                    // A walk under way could lead through a door and change the room.
                    !g.cinematic()
                        && g.walk.is_none()
                        && g.phase == Phase::Explore
                        && g.panel == Panel::World
                }
                "walk" => g.walk.is_some() && !g.cinematic(),
                _ => {
                    matches!(g.phase, Phase::Player | Phase::React | Phase::Enemy)
                        && (self.cue != "crowd" || g.order.len() >= 8)
                }
            }
        {
            self.active = true;
            self.lens.index = usize::from(here);
            println!(
                "Motion {:?} in {} at {:?}, {} in order",
                self.cue,
                g.campaign.title(),
                g.hero().at,
                g.order.len()
            );
        }
        if self.active {
            g.verify_fast = false;
        }
        // Preserve the spoken duration instead of the fast route's Skip.
        self.active
            && (self.cue == "orbit"
                || self.cue == "talk" && g.story.talk.as_ref().is_some_and(|t| !t.waiting))
    }

    pub(super) fn frame(&self, g: &Gate, input: &mut Input) -> Option<String> {
        if !self.active {
            return None;
        }
        let t = self.tick;
        if self.cue == "orbit" {
            match t {
                2 => park(g, input, (611, 285), t),
                4 | 15 | 133 | 144 => input.inject(
                    Injection::MouseButton {
                        button: MouseButton::Middle,
                        down: matches!(t, 4 | 133),
                    },
                    t,
                ),
                5..=13 | 134..=142 => input.inject(
                    Injection::MouseMotion {
                        dx: 0,
                        dy: if t < 100 { 22 } else { -22 },
                    },
                    t,
                ),
                14 | 155 => input.inject(
                    Injection::Key {
                        dik: Dik::Q,
                        down: t == 14,
                    },
                    t,
                ),
                52 | 110 => input.inject(
                    Injection::Wheel {
                        notches: if t == 52 { 6 } else { -8 },
                    },
                    t,
                ),
                164 | 206 => input.inject(
                    Injection::Key {
                        dik: Dik::W,
                        down: t == 164,
                    },
                    t,
                ),
                210 => press(input, Dik::HOME, t),
                _ => {}
            }
        }
        matches!(t, 3 | 18 | 38 | 75 | 101 | 112 | 150 | 190 | 225 | 249)
            .then(|| format!("motion-{t:03}"))
    }

    pub(super) fn loading(&mut self) {
        if self.active {
            self.transfer = Some(Instant::now());
        }
    }
    pub(super) fn active(&self) -> bool {
        self.active
    }

    pub(super) fn inspect(
        &mut self,
        h: &Handle,
        g: &Gate,
        start: Instant,
        readback: bool,
    ) -> Result<bool, String> {
        let elapsed = start.elapsed();
        if let Some(load) = self.transfer.take() {
            println!(
                "Door to {} in {} ms, first frame {} us",
                g.campaign.title(),
                load.elapsed().as_millis(),
                elapsed.as_micros()
            );
        } else if self.tick >= 18 && !readback && g.reload.is_none() {
            self.times.push(elapsed.as_micros());
        }
        if (!g.cinematic() || g.story.talk.is_some()) && !g.startup {
            self.lens.observe(h, g, self.tick)?;
            self.lenses += 1;
            if g.reload.is_none()
                && !g.cinematic()
                && g.hud.anchor.is_none()
                && self.cue != "orbit"
                && g.panel == Panel::World
            {
                self.subjects(h, g)?;
            }
        }
        self.talking += u32::from(g.story.talk.is_some());
        self.fighters = self.fighters.max(g.order.len());
        let room = g.campaign.journey.room;
        let pos = g.hero().at;
        if let Some((old, p)) = self.last.replace((room, pos))
            && room == old
        {
            let d = distance(p, pos);
            if d < 30. {
                self.moved += d;
            }
        }
        if self.tick.is_multiple_of(50) {
            let eye = h.camera(|c, _| c.eye()).ok_or("No camera")?;
            println!(
                "Sample {:3} {:?} {:?} player {:.1?} eye {:.1?} RT {} DLSS {} {:?}",
                self.tick,
                room,
                g.phase,
                pos,
                eye,
                g.display.rt_drawn,
                g.display.dlss_drawn,
                g.display.dlss_input
            );
        }
        self.tick += 1;
        if self.tick < LENGTH {
            std::thread::sleep(
                Duration::from_millis(u64::from(STEP)).saturating_sub(start.elapsed()),
            );
            return Ok(false);
        }
        if self.cue == "orbit" && (g.hud.anchor.is_some() || !self.lens.orbited()) {
            return Err("Lost camera orbit or recenter".into());
        }
        println!(
            "Visible subjects {:?} hidden {:?} follow misses {}",
            self.subjects, self.hidden, self.lag
        );
        self.times.sort_unstable();
        let n = self.times.len();
        if n > 0 {
            println!(
                "Frame time at {:?}, {} samples: p50 {} p95 {} max {} us",
                g.target_size(),
                n,
                self.times[n / 2],
                self.times[n * 95 / 100],
                self.times[n - 1]
            );
        }
        println!(
            "{} frames, {} lens checks, {} talking, {} combatants, {:.1} units moved",
            self.tick, self.lenses, self.talking, self.fighters, self.moved
        );
        Ok(true)
    }
    fn subjects(&mut self, h: &Handle, g: &Gate) -> Result<(), String> {
        use vtm_game::camera::{CameraWorld, ThingId};
        let focus = if g.phase == Phase::React {
            Some(g.current())
        } else {
            g.target
        };
        let target = focus.filter(|&j| {
            j >= g.team()
                && g.units[j].alive()
                && g.range(j) < 270.
                && g.map.sight(h, g.hero().at, g.units[j].at)
        });
        h.camera(|camera, world| {
            if camera.follow().target != Some(ThingId(g.hero().key as u32)) {
                self.lag += 1;
            }
            let space = world.tactical_space().ok_or("No camera collision")?;
            let eye = camera.eye();
            // From above the picture leaves out whatever hangs between lens and party.
            let above = camera.tactical_focus().is_some();
            for (slot, j) in [Some(HERO), target].into_iter().enumerate() {
                let Some(i) = j else {
                    continue;
                };
                let actor = &g.units[i];
                let visible = [0.6, 0.83, 0.38].iter().any(|k| {
                    let mut p = actor.at;
                    p[2] += k * actor.kind.height();
                    let (w, h) = g.layout().size;
                    g.hud.views.screen(p).is_some_and(|(x, y)| {
                        if x <= 0 || y <= 0 || x >= w as i32 || y >= h as i32 {
                            return false;
                        }
                        if g.hud.hidden {
                            return true;
                        }
                        let (u, v) = g.layout().bar((x, y));
                        let dx = (u - 640).abs();
                        let tray = dx < 548 && v >= g.dock_top();
                        let portraits =
                            g.phase != Phase::Explore && y < 82 && dx < 33 * g.order.len() as i32;
                        !(tray || portraits)
                    }) && (above || distance(space.limit(eye, p, 0.05), p) < 1.)
                });
                self.subjects[slot] += 1;
                if !visible {
                    self.hidden[slot] += 1;
                    if self.hidden[slot] == 1 {
                        println!(
                            "Hidden at {} {:?} {:?} from {:.1?} to {:.1?}, torso {:?}, tray {}",
                            self.tick,
                            g.phase,
                            actor.kind,
                            eye,
                            actor.at,
                            g.hud.views.screen([
                                actor.at[0],
                                actor.at[1],
                                actor.at[2] + actor.kind.height() * 0.6
                            ]),
                            g.dock_top()
                        );
                    }
                }
            }
            Ok(())
        })
        .ok_or("No motion camera")?
    }

    pub(super) fn finish(&self) -> Result<(), String> {
        if self.tick != LENGTH {
            return Err(format!(
                "Motion cue {} in {} not completed",
                self.cue, self.room
            ));
        }
        if self.lag > 0 || self.hidden != [0, 0] {
            return Err(format!(
                "Lost the followed actor on {} frames, obscured subjects {:?}",
                self.lag, self.hidden
            ));
        }
        if self.lenses == 0
            || self.cue == "walk" && self.moved < 1.
            || self.cue == "talk" && self.talking == 0
            || self.cue == "crowd" && self.fighters < 8
        {
            return Err(format!("Missing motion evidence for {}", self.cue));
        }
        Ok(())
    }
}
