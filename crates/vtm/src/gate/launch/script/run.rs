//! Turns the lines of a script into small steps, one device event or one
//! frame at a time, the way a hand would make them.
use super::super::*;
use super::expect::{Condition, Seen};
use super::parse::{Chord, Command, Probe};
use super::random::{self, Dice};
use super::report::{Report, ms, spread};
use super::target::{Target, zones};
use super::watch;
use std::time::Instant;
use vtm_platform::input::DeviceInput;

/// What a step may use between two frames.
pub(super) struct Desk<'a> {
    pub g: &'a mut Gate,
    pub h: Option<&'a Handle>,
    pub input: &'a mut Input,
    /// The clock of the event queue.
    pub now: u32,
    pub step: u32,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Op {
    Frame,
    Idle(u32),
    Point(Target),
    /// Moves in this many steps, so that a drag passes the ground between.
    Slide(Target, i32),
    Spot(i32, i32),
    Button(MouseButton, bool),
    Key(Dik, bool),
    Text(char),
    Wheel(i32),
    Until(Condition, u32),
    Expect(Condition),
    Shot(String),
    Film(Option<String>),
    Skip(u32),
    Calm,
    /// Sends the first events and measures. The others follow a frame later.
    Strike(Vec<Op>, Vec<Op>),
    Follow(Vec<Op>),
    Random(u32),
    Sane,
    /// Presses ESC until nothing is open any more, at most this often.
    Home(u32),
}
/// How long a response may take before it counts as none, in game time.
const PATIENCE: u32 = 2000;
struct Pulse {
    /// The world before the input, and whether it already moved by itself.
    before: u64,
    busy: bool,
    since: Instant,
    frames: u32,
    world: Option<(u32, f64)>,
}
struct Careless {
    dice: Dice,
    count: u32,
    gear: Vec<(Item, u32)>,
}
#[derive(Default)]
pub(super) struct Run {
    queue: VecDeque<Op>,
    keys: Vec<Dik>,
    buttons: Vec<MouseButton>,
    seen: Seen,
    /// The picture wanted from the next frame.
    pub shot: Option<String>,
    /// A film that begins here, or `None` inside for the end of one.
    pub film: Option<Option<String>>,
    world: u64,
    pulse: Option<Pulse>,
    careless: Option<Careless>,
}

pub(super) fn click_ops(at: Target, b: MouseButton, times: u8, mods: &[Dik]) -> Vec<Op> {
    let mut ops: Vec<_> = mods.iter().map(|k| Op::Key(*k, true)).collect();
    ops.extend([Op::Point(at), Op::Frame]);
    for _ in 0..times {
        ops.extend([
            Op::Button(b, true),
            Op::Frame,
            Op::Button(b, false),
            Op::Frame,
        ]);
    }
    ops.extend(mods.iter().rev().map(|k| Op::Key(*k, false)));
    ops.push(Op::Frame);
    ops
}
pub(super) fn drag_ops(from: Target, to: Target, steps: i32, mods: &[Dik]) -> Vec<Op> {
    let b = MouseButton::Left;
    let mut ops: Vec<_> = mods.iter().map(|k| Op::Key(*k, true)).collect();
    ops.extend([
        Op::Point(from),
        Op::Frame,
        Op::Button(b, true),
        Op::Frame,
        Op::Slide(to, steps),
        Op::Button(b, false),
        Op::Frame,
    ]);
    ops.extend(mods.iter().rev().map(|k| Op::Key(*k, false)));
    ops.push(Op::Frame);
    ops
}
fn down_ops(c: &Chord) -> Vec<Op> {
    let mut ops: Vec<_> = c.mods.iter().map(|k| Op::Key(*k, true)).collect();
    ops.push(Op::Key(c.key, true));
    if let Some(letter) = letter(c) {
        ops.push(Op::Text(letter));
    }
    ops
}
fn up_ops(c: &Chord) -> Vec<Op> {
    std::iter::once(c.key)
        .chain(c.mods.iter().rev().copied())
        .map(|k| Op::Key(k, false))
        .collect()
}
pub(super) fn chord_ops(c: &Chord, hold: u32) -> Vec<Op> {
    let mut ops = down_ops(c);
    ops.extend([Op::Frame, Op::Idle(hold)]);
    ops.extend(up_ops(c));
    ops.push(Op::Frame);
    ops
}
/// The character the system would send along with this key.
fn letter(c: &Chord) -> Option<char> {
    if c.mods.iter().any(|m| *m != Dik::LSHIFT) {
        return None;
    }
    let name = c.key.name()?;
    if name == "SPACE" {
        return Some(' ');
    }
    let mut chars = name.strip_prefix("KEY").unwrap_or(name).chars();
    let first = chars.next().filter(|_| chars.next().is_none())?;
    Some(if c.mods.is_empty() {
        first.to_ascii_lowercase()
    } else {
        first
    })
}
/// The key that types this character, if it needs no modifier.
fn key_of(c: char) -> Option<Dik> {
    match c {
        ' ' => Some(Dik::SPACE),
        c if c.is_ascii_alphanumeric() => Dik::from_key_name(&c.to_ascii_uppercase().to_string()),
        _ => None,
    }
}
/// The part of the game that is more than interface. Two equal numbers mean
/// that nobody moved, was hurt, or got or lost anything.
fn world(g: &Gate) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}{:?}{:?}{:?}", g.phase, g.target, g.armed, g.guard).hash(&mut h);
    (g.round, g.turn, g.walk.is_some(), g.pending.is_some()).hash(&mut h);
    (g.cinematic(), g.reload.is_some(), g.rules.stepping).hash(&mut h);
    for u in &g.units {
        u.at.map(f32::to_bits).hash(&mut h);
        (u.f.wounds, u.f.bashing, u.engaged, u.acted).hash(&mut h);
    }
    let bags = g.campaign.party.others.iter().map(|m| &m.bag);
    for b in std::iter::once(&g.campaign.bag).chain(bags) {
        for i in Item::ALL {
            (b.count(*i), b.worn(*i)).hash(&mut h);
        }
        (b.ranged, b.sheathed, b.lit).hash(&mut h);
    }
    g.campaign.stash.hash(&mut h);
    h.finish()
}

impl Run {
    /// Whether something still waits that could fail.
    pub fn asks(&self) -> bool {
        let quiet = |op: &Op| {
            matches!(
                op,
                Op::Frame | Op::Idle(_) | Op::Button(..) | Op::Key(_, false)
            )
        };
        !self.queue.iter().all(quiet)
    }
    /// A new level has loaded. Nothing is held and nothing is remembered.
    pub fn rest(&mut self) {
        *self = Self::default();
        self.settle();
    }
    /// Lets the picture catch up before the next name is looked up.
    pub fn settle(&mut self) {
        self.queue
            .extend([Op::Frame, Op::Frame, Op::Frame, Op::Frame]);
    }
    pub fn begin(&mut self, cmd: &Command, d: &mut Desk, r: &mut Report) {
        if touches(cmd) {
            self.seen.places = d.g.units.iter().map(|u| u.at).collect();
        }
        let ops = match cmd {
            Command::Move(t) => vec![Op::Point(t.clone()), Op::Frame],
            Command::Button(b, down, at) => at
                .iter()
                .flat_map(|t| [Op::Point(t.clone()), Op::Frame])
                .chain([Op::Button(*b, *down), Op::Frame])
                .collect(),
            Command::Click {
                target,
                button,
                times,
                mods,
            } => click_ops(target.clone(), *button, *times, mods),
            Command::Drag {
                from,
                to,
                slow,
                mods,
            } => drag_ops(from.clone(), to.clone(), if *slow { 12 } else { 4 }, mods),
            Command::Key(c) => chord_ops(c, 0),
            Command::Hold(c, ms) => chord_ops(c, *ms),
            Command::Stay(c, down) => {
                let mut ops = if *down { down_ops(c) } else { up_ops(c) };
                ops.push(Op::Frame);
                ops
            }
            Command::Type(s) => s.chars().flat_map(typed).collect(),
            Command::Wheel(n, at) => at
                .iter()
                .flat_map(|t| [Op::Point(t.clone()), Op::Frame])
                .chain([Op::Wheel(*n), Op::Frame])
                .collect(),
            Command::Wait(ms) => vec![Op::Idle(*ms)],
            Command::Until(c, ms) => vec![Op::Until(c.clone(), *ms)],
            Command::Expect(c) => vec![Op::Expect(c.clone())],
            Command::Shot(n) => vec![Op::Shot(n.clone()), Op::Frame],
            Command::Film(n) => vec![Op::Film(n.clone())],
            Command::Scene(cue) => {
                d.g.story.introduce(*cue);
                d.g.story.queued = Some(*cue);
                vec![Op::Frame]
            }
            Command::Response(p) => response(p),
            Command::SkipScene => vec![Op::Skip(200)],
            Command::Crowd(n) => {
                let now = d.g.ui.now;
                d.g.open_crowd(*n, now);
                vec![Op::Frame]
            }
            Command::Beast(spur) => {
                d.g.unleash(*spur);
                vec![Op::Frame]
            }
            Command::Blood(n) => {
                if let Some(v) = d.g.vitae_mut(HERO) {
                    v.pool = *n;
                }
                vec![Op::Frame]
            }
            Command::Wounds(n, who) => {
                match who.unit(d.g) {
                    Ok(i) => d.g.units[i].f.wounds = *n,
                    Err(e) => r.fail(&e),
                }
                vec![Op::Frame]
            }
            Command::Random(n, seed) => {
                self.careless = Some(Careless {
                    dice: Dice::new(*seed),
                    count: *n,
                    gear: random::gear(d.g),
                });
                vec![Op::Random(*n)]
            }
            Command::Stand(m, t) => {
                match stand(d, *m, t) {
                    Ok(()) => self.settle(),
                    Err(e) => r.fail(&e),
                }
                vec![]
            }
            Command::CostOn => {
                watch::clear_costs();
                vec![]
            }
            Command::CostReport(name) => {
                let (paint, whole) = watch::costs();
                r.say(&format!(
                    "cost {name}: {} pictures of the interface, {}",
                    paint.len(),
                    spread(&paint)
                ));
                r.say(&format!(
                    "cost {name}, with check, upload and drawing: {}",
                    spread(&whole)
                ));
                vec![]
            }
            Command::Regions => {
                regions(&zones(d.g)).iter().for_each(|l| r.say(l));
                for s in d.g.ui.spots.iter().filter(|_| d.g.new_screen()) {
                    r.say(&format!("spot {:?} {:?}", s.id, d.g.hud.units(s.rect)));
                }
                vec![]
            }
            Command::Life => {
                (d.h.iter()).for_each(|h| d.g.life_told(h).iter().for_each(|l| r.say(l)));
                vec![]
            }
            // The script itself answers these before a run begins.
            Command::Start(_)
            | Command::Company(_)
            | Command::Seed(_)
            | Command::Learned(_)
            | Command::NewScreen
            | Command::Settings(_)
            | Command::Step(_)
            | Command::Size(..)
            | Command::Shapes => vec![],
        };
        self.queue.extend(ops);
    }
    /// Plays up to the next frame. False means that the line is finished.
    pub fn play(&mut self, d: &mut Desk, r: &mut Report) -> bool {
        while let Some(op) = self.queue.pop_front() {
            match self.act(op, d, r) {
                Ok(false) => {}
                Ok(true) => return true,
                Err(e) => {
                    r.fail(&e);
                    self.let_go();
                }
            }
        }
        false
    }
    /// After a failed line nothing may stay pressed.
    fn let_go(&mut self) {
        self.queue.clear();
        self.pulse = None;
        self.careless = None;
        watch::relax();
        let buttons = self.buttons.iter().map(|b| Op::Button(*b, false));
        let keys = self.keys.iter().map(|k| Op::Key(*k, false));
        self.queue.extend(buttons.chain(keys));
        self.queue.push_back(Op::Frame);
    }
    fn front(&mut self, ops: Vec<Op>) {
        for op in ops.into_iter().rev() {
            self.queue.push_front(op);
        }
    }
    fn act(&mut self, op: Op, d: &mut Desk, r: &mut Report) -> Result<bool, String> {
        match op {
            Op::Frame => return Ok(true),
            Op::Idle(0) => {}
            Op::Idle(ms) => {
                self.queue.push_front(Op::Idle(ms.saturating_sub(d.step)));
                return Ok(true);
            }
            Op::Point(t) => {
                let (x, y) = t.find(d.g, d.h)?;
                self.point(d, x, y)?;
            }
            Op::Spot(x, y) => self.point(d, x, y)?,
            Op::Slide(t, steps) => {
                let to = t.find(d.g, d.h)?;
                let (x, y) = self.seen.pointer;
                let part = |a: i32, b: i32, i: i32| a + (b - a) * i / steps;
                let way = (1..=steps)
                    .flat_map(|i| [Op::Spot(part(x, to.0, i), part(y, to.1, i)), Op::Frame]);
                self.front(way.collect());
            }
            Op::Button(b, down) => self.button(d, b, down),
            Op::Key(k, down) => self.key(d, k, down),
            Op::Text(c) => d.input.device(DeviceInput::Text(c.into()), d.now),
            Op::Wheel(n) => d
                .input
                .device(DeviceInput::Wheel { notches: n as f32 }, d.now),
            Op::Until(c, left) => {
                if let Err(e) = c.check(d.g, &self.seen) {
                    if left == 0 {
                        return Err(e);
                    }
                    let left = left.saturating_sub(d.step);
                    self.queue.push_front(Op::Until(c, left));
                    return Ok(true);
                }
            }
            Op::Expect(c) => c.check(d.g, &self.seen)?,
            Op::Shot(name) => {
                if let (Some(h), Some(anchor)) = (d.h, d.g.hud.anchor) {
                    h.run(|r, _| {
                        log::info!(
                            "Camera {name}: anchor {anchor:?}, pivot {:?}, eye {:?}, sector {:?}",
                            r.camera.tactical_focus(),
                            r.camera.eye(),
                            r.camera.sector()
                        );
                    });
                }
                self.shot = Some(name);
            }
            Op::Film(name) => {
                self.film = Some(name);
                return Ok(true);
            }
            Op::Skip(left) => {
                if d.g.cinematic() {
                    if left == 0 {
                        return Err("the scene does not end".into());
                    }
                    self.front(vec![
                        Op::Key(Dik::ESCAPE, true),
                        Op::Frame,
                        Op::Key(Dik::ESCAPE, false),
                        Op::Idle(100),
                        Op::Skip(left - 1),
                    ]);
                }
            }
            Op::Calm => {
                self.world = world(d.g);
                watch::calm();
            }
            Op::Strike(first, then) => {
                let before = world(d.g);
                self.pulse = Some(Pulse {
                    before,
                    busy: before != self.world,
                    since: Instant::now(),
                    frames: 0,
                    world: None,
                });
                watch::alert();
                self.front(vec![Op::Frame, Op::Follow(then)]);
                self.front(first);
            }
            Op::Follow(then) => {
                if self.followed(d.step, r) {
                    self.front(then);
                } else {
                    self.front(vec![Op::Frame, Op::Follow(vec![])]);
                    self.front(then);
                }
            }
            Op::Random(left) => self.careless_step(left, d, r),
            Op::Sane => self.sane(d.g)?,
            Op::Home(left) => self.home(left, d.g)?,
        }
        Ok(false)
    }
    fn point(&mut self, d: &mut Desk, x: i32, y: i32) -> Result<(), String> {
        let (a, b) = self.seen.pointer;
        self.seen.pointer = (x, y);
        d.input.device(
            DeviceInput::MouseMotion {
                x: x as f32,
                y: y as f32,
                xrel: (x - a) as f32,
                yrel: (y - b) as f32,
            },
            d.now,
        );
        match d.input.cursor() {
            c if c == (x, y) => Ok(()),
            c => Err(format!("the pointer stands at {c:?}, not at {x},{y}")),
        }
    }
    fn button(&mut self, d: &mut Desk, button: MouseButton, down: bool) {
        if down {
            if self.careless.is_some() && random::harms(d.g, self.seen.pointer) {
                return;
            }
            self.buttons.push(button);
        } else if let Some(i) = self.buttons.iter().position(|b| *b == button) {
            self.buttons.remove(i);
        } else {
            return;
        }
        d.input
            .device(DeviceInput::MouseButton { button, down }, d.now);
    }
    fn key(&mut self, d: &mut Desk, k: Dik, down: bool) {
        if down {
            self.keys.push(k);
        } else {
            self.keys.retain(|held| *held != k);
        }
        if let Some(scancode) = k.to_scancode() {
            let ctrl = self.keys.contains(&Dik::LCONTROL);
            d.input.device(
                DeviceInput::Key {
                    scancode,
                    down,
                    repeat: false,
                    ctrl,
                },
                d.now,
            );
        }
    }
    /// Looks at the world right after a frame.
    pub fn painted(&mut self, g: &mut Gate, r: &mut Report) {
        if let Some(p) = &mut self.pulse {
            p.frames += 1;
            if p.world.is_none() && world(g) != p.before {
                p.world = Some((p.frames, ms(p.since.elapsed())));
            }
        }
        if g.exit && self.careless.is_some() {
            g.exit = false;
            r.fail("a careless input left the game");
        }
    }
    /// True as soon as both answers are in or the patience is over.
    fn followed(&mut self, step: u32, r: &mut Report) -> bool {
        let Some(p) = &self.pulse else {
            return true;
        };
        let seen = watch::change();
        if p.frames * step < PATIENCE && (seen.is_none() || p.world.is_none()) {
            return false;
        }
        let picture = seen.map_or("none".into(), |c| {
            format!(
                "picture {} after {} ms of play, {:.1} ms of computing, {} shapes",
                c.frame,
                c.frame * step,
                ms(c.after),
                c.shapes
            )
        });
        let world = match p.world {
            _ if p.busy => "was already moving".into(),
            None => "none".into(),
            Some((n, t)) => format!("frame {n} after {} ms of play, {t:.1} ms", n * step),
        };
        r.say(&format!("response, interface: {picture}. World: {world}"));
        self.pulse = None;
        watch::relax();
        true
    }
    fn careless_step(&mut self, left: u32, d: &mut Desk, r: &mut Report) {
        let Some(c) = &mut self.careless else {
            return;
        };
        if left == 0 {
            r.say(&format!(
                "{} careless inputs, nothing lost or stuck",
                c.count
            ));
            self.careless = None;
            if d.g.new_screen() {
                self.front(vec![Op::Home(12)]);
            }
            return;
        }
        let mut ops = random::next(d.g, &mut c.dice);
        ops.extend([Op::Sane, Op::Random(left - 1)]);
        self.front(ops);
    }
    /// ESC has to lead back to the world from everywhere.
    fn home(&mut self, left: u32, g: &Gate) -> Result<(), String> {
        let Some(open) = random::left_open(g) else {
            return Ok(());
        };
        if left == 0 {
            return Err(format!("ESC does not close {open}"));
        }
        let esc = Chord {
            mods: vec![],
            key: Dik::ESCAPE,
        };
        let mut ops = chord_ops(&esc, 200);
        ops.push(Op::Home(left - 1));
        self.front(ops);
        Ok(())
    }
    /// The rules that hold after any input whatsoever.
    fn sane(&mut self, g: &Gate) -> Result<(), String> {
        let Some(c) = &mut self.careless else {
            return Ok(());
        };
        if g.new_screen() {
            random::tidy(g)?;
        }
        let stuck = [
            ("a carried item", g.hud.drag.is_some()),
            ("a carried square", g.hud.moving.is_some()),
            ("a divider", g.hud.resize.is_some()),
            ("the turning figure", g.hud.spinning),
        ];
        if let Some((what, _)) = stuck.iter().find(|s| s.1) {
            return Err(format!(
                "{what} still hangs on the pointer after the release"
            ));
        }
        let now = random::gear(g);
        let lost = c.gear.iter().zip(&now).find(|(a, b)| a.1 > b.1);
        if let Some(((i, a), (_, b))) = lost {
            return Err(format!("{} went from {a} to {b}", i.name()));
        }
        c.gear = now;
        Ok(())
    }
}
/// One line for each action. Figures are cut into strips one pixel high, so
/// only the largest box of a name is written out.
pub(super) fn regions(all: &[([i32; 4], Action)]) -> Vec<String> {
    let mut names: Vec<(Action, usize, [i32; 4])> = vec![];
    for &(r, a) in all {
        match names.iter_mut().find(|n| n.0 == a) {
            Some(n) => {
                n.1 += 1;
                if r[2] * r[3] > n.2[2] * n.2[3] {
                    n.2 = r;
                }
            }
            None => names.push((a, 1, r)),
        }
    }
    let line = |&(a, n, [x, y, w, h]): &(Action, usize, [i32; 4])| {
        let copies = if n > 1 {
            format!(" ({n} boxes)")
        } else {
            String::new()
        };
        format!("{a:?} at {x},{y} size {w}x{h}{copies}")
    };
    names.iter().map(line).collect()
}
/// Lines after which "position NAME moved" starts to count anew.
fn touches(c: &Command) -> bool {
    matches!(
        c,
        Command::Click { .. }
            | Command::Drag { .. }
            | Command::Key(_)
            | Command::Wheel(..)
            | Command::Hold(..)
            | Command::Stay(..)
            | Command::Button(..)
            | Command::Response(_)
            | Command::Random(..)
    )
}
fn typed(c: char) -> Vec<Op> {
    let mut ops = vec![Op::Text(c), Op::Frame];
    if let Some(k) = key_of(c) {
        ops.insert(0, Op::Key(k, true));
        ops.push(Op::Key(k, false));
    }
    ops
}
fn response(p: &Probe) -> Vec<Op> {
    let b = MouseButton::Left;
    let (mut ops, first, then) = match p {
        Probe::Click(t) => (
            vec![Op::Point(t.clone()), Op::Frame],
            vec![Op::Button(b, true)],
            vec![Op::Button(b, false)],
        ),
        Probe::Key(c) => (vec![], down_ops(c), up_ops(c)),
    };
    // Tooltips fade in, so the picture first has to come to rest.
    ops.extend([Op::Idle(1000), Op::Calm]);
    ops.extend(std::iter::repeat_n(Op::Frame, 16));
    ops.extend([Op::Strike(first, then), Op::Frame]);
    ops
}
/// Puts the company near somebody. This is the one step without a hand: a
/// fresh profile has no save that already stands in front of a foe.
fn stand(d: &mut Desk, metres: f32, to: &Target) -> Result<(), String> {
    let h = d.h.ok_or("no level is loaded")?;
    let (there, name) = to.place(d.g)?;
    let tree = d.g.map.tree(there);
    let far = metres * METRE;
    let spot = (0..32)
        .map(|k| {
            let turn = k as f32 * std::f32::consts::TAU / 32.;
            let p = [
                there[0] + turn.cos() * far,
                there[1] + turn.sin() * far,
                there[2],
            ];
            d.g.map.locate(p)
        })
        .filter(|(_, p)| (distance(*p, there) - far).abs() < METRE * 0.5)
        .filter_map(|(cell, p)| {
            let way = d.g.map.route(&tree, there, p)?;
            Some((nav::length(there, &way), cell, p))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|s| s.0 < far * 1.5 + METRE)
        .ok_or_else(|| format!("no free ground {metres} m from {name}"))?;
    for u in 0..d.g.team() {
        // The others stand behind the leader, a step apart.
        let back = u as f32 * METRE;
        let away = [0, 1].map(|k| (spot.2[k] - there[k]) / far.max(1.) * back);
        let p = [spot.2[0] + away[0], spot.2[1] + away[1], spot.2[2]];
        let (cell, at) = d.g.map.locate(p);
        (d.g.units[u].cell, d.g.units[u].at) = (cell, at);
        let key = d.g.units[u].key;
        h.run(|r, _| world::place(r, key, at));
    }
    d.g.hud.anchor = None;
    Ok(())
}
