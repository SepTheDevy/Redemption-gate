//! Every large surface of the interface, one after the other, from a copy of
//! a save. --verify --screens-test --check-save <save> --chapter-test 1 leaves
//! a picture of each. --screens-cost measures them instead. --sizes=150,120
//! sets the size of the interface and of its text, and --screens-resize gives
//! the window another size for a moment while each surface is open.
use super::*;
use render::perf;
use std::cell::Cell;

thread_local! {
    static PAINTED: Cell<u64> = const { Cell::new(0) };
}

/// Counts what is allocated while the interface is painted. Only a program
/// built with `bench-alloc` can tell.
pub(in crate::gate) struct Count(Option<u64>);
impl Count {
    pub(in crate::gate) fn start() -> Self {
        Self(crate::bench::alloc_totals().map(|t| t.0))
    }
}
impl Drop for Count {
    fn drop(&mut self) {
        if let (Some(before), Some((now, _))) = (self.0, crate::bench::alloc_totals()) {
            PAINTED.set(now - before);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Surface {
    Hidden,
    World,
    Open(Panel),
    Loot,
    Title,
    Fight,
    Aim,
    Talk,
}
use Surface::*;

const LIST: [(&str, Surface); 29] = [
    ("hidden", Hidden),
    ("explore", World),
    ("bag", Open(Panel::Inventory)),
    ("armoury", Open(Panel::Jewels)),
    ("character", Open(Panel::Sheet)),
    ("training", Open(Panel::Training)),
    ("map", Open(Panel::Map)),
    ("journal", Open(Panel::Journal)),
    ("log", Open(Panel::Log)),
    ("storage", Open(Panel::Camp)),
    ("loot", Loot),
    ("powers", Open(Panel::Customize(0, None))),
    ("maneuvers", Open(Panel::Maneuvers(0))),
    ("pause", Open(Panel::Menu)),
    ("options", Open(Panel::Options)),
    ("display", Open(Panel::Display)),
    ("sizes", Open(Panel::HudSize)),
    ("audio", Open(Panel::Audio)),
    ("keys", Open(Panel::Keys)),
    ("saves", Open(Panel::Saves)),
    ("confirm", Open(Panel::Confirm)),
    ("quit", Open(Panel::Quit)),
    ("departure", Open(Panel::Departure)),
    ("victory", Open(Panel::Victory)),
    ("title", Title),
    ("fight", Fight),
    ("aim", Aim),
    ("planner", Open(Panel::Planner)),
    ("dialogue", Talk),
];

/// Frames before a surface counts as standing still, and frames measured with
/// the clock and with the wait for the graphics card.
const SETTLE: u32 = 14;
const TIMED: u32 = 120;
const WAITED: u32 = 60;

#[derive(Default)]
pub(super) struct Probe {
    pub(super) cost: bool,
    resize: bool,
    /// The size of the interface and of its text in percent.
    sizes: Option<(u32, u32)>,
    ready: bool,
    index: usize,
    frame: u32,
    waited: u32,
    /// The slowest picture while a surface is new.
    first: f64,
    ui: Vec<f64>,
    gpu: Vec<f64>,
    allocations: Vec<u64>,
    bare: f64,
}
impl Probe {
    pub(super) fn read(args: &[String]) -> Option<Self> {
        let has = |name: &str| args.iter().any(|a| a == name);
        (has("--screens-test") || has("--screens-cost")).then(|| Self {
            cost: has("--screens-cost"),
            resize: has("--screens-resize"),
            sizes: args.iter().find_map(|a| {
                let (size, text) = a.strip_prefix("--sizes=")?.split_once(',')?;
                Some((size.parse().ok()?, text.parse().ok()?))
            }),
            ..Self::default()
        })
    }
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
        shot: &mut Option<String>,
    ) -> Result<bool, String> {
        if !self.ready {
            self.ready = g.panel == Panel::World && !g.cinematic() && g.ready();
            if g.cinematic() && t % 5 == 1 {
                press(input, Dik::ESCAPE, t);
            }
            if t > 600 {
                return Err(format!("No quiet scene: {:?} {}", g.panel, g.note));
            }
            // Everything measured is drawn, also without a picture.
            g.verify_fast = !self.cost;
            if let Some((size, text)) = self.sizes {
                g.settings.interface_size = size.clamp(80, 200);
                g.settings.text_size = text.clamp(100, 150);
            }
            return Ok(false);
        }
        let Some(&(name, surface)) = LIST.get(self.index) else {
            return Ok(true);
        };
        if self.frame == 0 && self.waited == 0 {
            open(g, h, surface)?;
            let at = if matches!(surface, Open(_) | Title | Loot) {
                (8, 8)
            } else {
                (700, 330)
            };
            input.inject(Injection::MouseMove { x: at.0, y: at.1 }, t);
        }
        if !settled(g, input, surface, t) {
            self.waited += 1;
            if self.waited > 1500 {
                println!("{name} did not come up: {:?} {:?}", g.panel, g.phase);
                self.next(g);
            }
            return Ok(false);
        }
        self.frame += 1;
        let done = if self.cost {
            self.measure(name)
        } else {
            if self.resize && (self.frame == 3 || self.frame == 6) {
                let (w, h) = g.display.pixels;
                let small = self.frame == 3;
                g.display.pixels = match small {
                    true => (w / 2, h / 4 * 3),
                    false => (w * 2, h / 3 * 4),
                };
            }
            if self.frame == SETTLE {
                *shot = Some(format!("screen-{name}"));
            }
            self.frame > SETTLE
        };
        if done {
            self.next(g);
        }
        Ok(false)
    }
    fn next(&mut self, g: &mut Gate) {
        self.index += 1;
        self.frame = 0;
        self.waited = 0;
        g.startup = false;
        g.hud.hidden = false;
        g.panel = Panel::World;
    }
    /// The numbers of the frame before this one.
    fn measure(&mut self, name: &str) -> bool {
        let ms = |f: &perf::FrameNumbers, s| f.step(s).as_secs_f64() * 1000.;
        let last = perf::take_frame();
        match self.frame {
            1 => perf::set_timing(true),
            f if f <= SETTLE + 1 => self.first = self.first.max(ms(&last, perf::Step::Ui)),
            f if f <= SETTLE + 1 + TIMED => {
                self.ui.push(ms(&last, perf::Step::Ui));
                self.allocations.push(PAINTED.get());
            }
            f if f == SETTLE + 2 + TIMED => perf::set_enabled(true),
            f if f <= SETTLE + 4 + TIMED => {}
            f if f <= SETTLE + 4 + TIMED + WAITED => {
                self.gpu.push(ms(&last, perf::Step::GpuWait));
            }
            _ => {
                perf::set_enabled(false);
                let at = |v: &mut Vec<f64>, part: f64| {
                    v.sort_by(f64::total_cmp);
                    v[((v.len() - 1) as f64 * part) as usize]
                };
                let gpu = at(&mut self.gpu, 0.5);
                if name == "hidden" {
                    self.bare = gpu;
                }
                self.allocations.sort_unstable();
                println!(
                    "{name}: processor {:.3} ms, slowest twentieth {:.3} ms, first {:.3} ms, graphics card {:.3} ms, allocations {}",
                    at(&mut self.ui, 0.5),
                    at(&mut self.ui, 0.95),
                    std::mem::take(&mut self.first),
                    gpu - self.bare,
                    self.allocations[self.allocations.len() / 2],
                );
                self.ui.clear();
                self.gpu.clear();
                self.allocations.clear();
                return true;
            }
        }
        false
    }
}

fn open(g: &mut Gate, h: &Handle, surface: Surface) -> Result<(), String> {
    match surface {
        Hidden => g.hud.hidden = true,
        World => {}
        Open(p) => {
            g.act(h, Action::Open(p));
            g.panel = p;
        }
        Loot => {
            let chest = |s: &Site| s.kind == SiteKind::Loot && !s.used && !s.loot.is_empty();
            if let Some(i) = g.sites.iter().position(chest) {
                g.panel = Panel::Loot(i);
            }
        }
        Title => {
            g.startup = true;
            g.has_save = true;
            g.panel = Panel::Start;
        }
        Fight => {
            let at = g.hero().at;
            let foe = (g.team()..g.units.len())
                .filter(|&i| g.units[i].alive())
                .min_by(|&a, &b| {
                    let far = |i: usize| distance(at, g.units[i].at);
                    far(a).total_cmp(&far(b))
                })
                .ok_or("Nobody to fight in this chapter")?;
            g.alert(h, Some(foe));
        }
        Aim => {
            if let Some(foe) = g
                .target
                .or(g.order.iter().copied().find(|&i| i >= g.team()))
            {
                g.act(
                    h,
                    Action::Open(Panel::Targeting(
                        foe,
                        Attack::Strike,
                        targeting::Origin::World,
                    )),
                );
            }
        }
        Talk => {
            g.phase = Phase::Explore;
            g.start_talk(h, prague::dialogue::Cue::Smith);
        }
    }
    Ok(())
}

/// Whether the surface has come up. A fight has to reach the player's turn and
/// a conversation its first question.
fn settled(g: &mut Gate, input: &mut Input, surface: Surface, t: u32) -> bool {
    match surface {
        Fight => {
            if g.phase == Phase::React && t.is_multiple_of(8) {
                press(input, Dik::RETURN, t);
            }
            g.phase == Phase::Player && g.ready()
        }
        Talk => {
            let Some(talk) = g.story.talk.as_mut() else {
                return false;
            };
            if !talk.waiting && t.is_multiple_of(5) {
                talk.timer = 0;
            }
            talk.waiting
        }
        _ => true,
    }
}
