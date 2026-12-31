//! The original scene scripts, read from the player's own copy of the game.
//!
//! Every room comes with small programs that pose the people in it, hand them their props, send
//! them for a walk and answer to each line of a conversation. They run here as they are. The
//! [`Hand`] carries out what belongs to the picture and leaves quests, parties and doors to the
//! Gate's own rules.
pub(in crate::gate) mod answers;
mod cast;
mod convent;
mod doubles;
mod engines;
mod eye;
mod fights;
mod hand;
mod lair;
mod later;
mod leaving;
mod life;
mod magic;
mod moments;
mod openings;
mod passer;
mod prowler;
mod pulse;
mod serpent;
mod shards;
#[cfg(test)]
mod tests;
mod toss;
mod triggers;
mod tunes;
mod veil;
mod walks;
mod wheel;

use super::*;
use hand::{Hand, Mode};
pub(super) use hand::{fade, set_on_mark};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
};
use vtm_game::camera::director::Beat;
use vtm_script::playback::{Instance, Machine, Value};
use walks::Walk;

/// Takes every fade and flash away.
pub(super) fn light_up(h: &Handle) {
    h.camera_do(|cam| cam.clear_all_effects());
}

/// The first number of the scripts themselves, far above every thing in a room.
const SCRIPT: i32 = 0x4000_0000;
/// A closing move may take this long. Longer timers belong to the fight or the walk that follows.
const TAIL: i32 = 16_000;
/// How long a queued conversation waits for the script to call for it.
const PATIENCE: u32 = 14_000;
/// Some conversations begin a little after the company has come in.
fn pause_before(cue: Cue) -> u32 {
    match cue {
        Cue::Shadows => 2_000,
        _ => 0,
    }
}
/// No closing scene is longer than this, however many timers follow each other.
const LONGEST: u32 = 45_000;
/// Endings that the Gate shows blow by blow. The script would only wait until its own fight is over.
const OURS: [Cue; 1] = [Cue::Stowaways];

/// A script of the room and the thing it is bound to.
pub(super) struct Script {
    pub key: usize,
    pub class: Rc<str>,
    pub object: Rc<Instance>,
}

struct Timer {
    script: i32,
    id: i32,
    left: i32,
    args: [f32; 4],
    mode: Mode,
}

/// A conversation that has ended while the script still has something to show.
pub(super) struct Closing {
    cue: Cue,
    branch: Vec<u8>,
    result: i32,
    ms: u32,
}

#[derive(Default)]
pub(in crate::gate) struct Originals {
    machine: Option<Machine>,
    cast: Vec<Script>,
    timers: Vec<Timer>,
    walks: Vec<Walk>,
    /// Guards, policemen, foes and rats on their way through the room.
    rounds: Vec<life::Round>,
    /// How long ago a foe on his round last looked for the company.
    looked: i32,
    /// Levers that somebody of the scene has moved, and who did it.
    pressed: Vec<(i32, i32)>,
    /// The number a script wants to hear when something happens to a thing.
    captures: HashMap<(i32, i32), i32>,
    /// Marks that only the room's opening has set. They are not saved.
    passing: HashMap<i32, bool>,
    /// The script behind the running conversation, with the file it came from.
    current: Option<(usize, &'static str)>,
    starting: bool,
    /// The conversation a script has called for.
    asked: Option<String>,
    /// The camera path a script has called for.
    path: Option<(String, f32)>,
    eye: eye::Eye,
    /// How long the last such path still runs, and the script that waits for its end.
    path_ms: i32,
    path_by: Option<i32>,
    /// The scene is being skipped: everything happens at once and in silence.
    hushed: bool,
    /// A script has stopped the people of the room.
    held: bool,
    /// The script has given the camera and the people back to the game.
    released: bool,
    /// The conversation whose lead has been shown.
    led: Option<Cue>,
    /// The opening of the room is the whole scene.
    whole: bool,
    /// How long a scene without a conversation has been running.
    pub(super) beat: Option<u32>,
    /// What the Gate does once it is over.
    pub(in crate::gate) then: Option<answers::Then>,
    /// The places of the room where something happens once.
    watch: Vec<moments::Watch>,
    /// The foes a scene has just let out. They come as soon as it is over.
    pub(in crate::gate) coming: Vec<usize>,
    /// What somebody says without a conversation.
    said: Option<moments::Bark>,
    counter: moments::Counter,
    prowl: Option<prowler::Prowl>,
    /// Milliseconds since the last heartbeat in the freighter's hold.
    pulse: u32,
    toss: toss::Toss,
    later: Vec<later::Later>,
    shards: shards::Shards,
    /// The people a script has moved in this conversation.
    posed: HashSet<i32>,
    /// Whom the script has given something to do since the last line began.
    pub(super) acts: Vec<i32>,
    spawned: HashSet<i32>,
    /// Who has died in the scene, until the scripts have heard of it.
    fallen: Vec<i32>,
    /// Companions and foes that a script has taken out of the picture.
    hidden: Vec<i32>,
    veil: veil::Veil,
    /// The music of a long fight is playing, and what the room played before.
    fighting: bool,
    before: tunes::Before,
    /// The music a script has put on. A save in the middle of a fight keeps its name.
    tune: Option<String>,
    /// The music comes from such a save, so no script waits to end it.
    resumed: bool,
    /// The conversation mark the company stands on.
    pub(super) mark: Option<i32>,
    waited: u32,
    pub(super) closing: Option<Closing>,
    /// The script has shown what follows on the last conversation.
    pub(in crate::gate) staged: bool,
    pulls: triggers::Pulls,
    magic: magic::Magic,
    mill: Option<wheel::Mill>,
    /// The rock behind Ahzra is on the first half of its way.
    pub(in crate::gate) rock: bool,
    /// The passer-by on the bridge.
    passer: Option<passer::Passer>,
    /// How long the place still comes out of the dark, and how long that takes in all.
    pub(super) dark: (u32, u32),
}

impl Originals {
    /// Whether the game stands still for something a script shows.
    pub(in crate::gate) fn shows(&self) -> bool {
        self.beat.is_some()
    }

    /// Whether the script still has something to show after the last line.
    fn lingers(&self) -> bool {
        self.asked.is_none()
            && (self.path_ms > 0
                || !self.fallen.is_empty()
                || self
                    .timers
                    .iter()
                    .any(|t| t.mode == Mode::Scene && t.left <= TAIL))
    }

    /// How long the timers of a closing still run.
    fn tail(&self) -> u32 {
        let own = self.timers.iter().filter(|t| t.mode == Mode::Scene);
        own.filter(|t| t.left <= TAIL)
            .map(|t| t.left.max(0) as u32)
            .max()
            .unwrap_or(0)
    }

    /// The script that starts a conversation, and the method that does it.
    fn starter(&mut self, file: &str) -> Option<(usize, String, String)> {
        let machine = self.machine.as_mut()?;
        let full = format!("{file}.nco");
        let own = self.cast.iter().enumerate().find_map(|(i, s)| {
            let class = machine.class(&s.class)?;
            let found = class
                .mentions(&full)
                .find(|m| !m.fixed() && !hand::is_event(&m.name))?;
            Some((i, found.name.to_string(), found.kind.to_string()))
        });
        own.or_else(|| {
            let (class, event, _) = cast::event_of(file)?;
            let i = self.script_of(class)?;
            let kind = if event == "timer" {
                "(IFFFF)V"
            } else {
                "(III)V"
            };
            Some((i, event.to_owned(), kind.to_owned()))
        })
    }

    /// A new order replaces the old one. Four movers that send each other round in the same moment
    /// would otherwise double their arrivals with every lap.
    fn sets_off(&mut self, walk: Walk) {
        self.walks.retain(|w| w.thing != walk.thing);
        self.walks.push(walk);
    }

    /// The script has sent this person on their way in the running scene.
    pub(super) fn strides(&self, id: i32) -> bool {
        (self.walks.iter()).any(|w| w.mode == Mode::Scene && w.thing == id)
    }

    /// Whether a script has given this person something to do.
    pub(super) fn poses(&self, id: i32) -> bool {
        self.posed.contains(&id) || self.walks.iter().any(|w| w.thing == id)
    }
}

impl Gate {
    /// Whether the original scene moves this person at the moment.
    pub(super) fn scripted(&self, h: &Handle, key: usize) -> bool {
        self.bites(key)
            || h.run(|r, _| self.story.originals.poses(r.guid(key)))
                .unwrap_or(false)
    }

    /// Runs one method of a script. False when the script has no such method.
    fn tell_script(
        &mut self,
        h: &Handle,
        script: usize,
        mode: Mode,
        (name, kind): (&str, &str),
        args: &[Value],
    ) -> bool {
        let Some(object) = self
            .story
            .originals
            .cast
            .get(script)
            .map(|s| s.object.clone())
        else {
            return false;
        };
        let Some(mut machine) = self.story.originals.machine.take() else {
            return false;
        };
        let mut hand = Hand::new(self, h, mode);
        hand.script = SCRIPT + script as i32;
        let told = machine.tell(&mut hand, &object, name, kind, args);
        self.story.originals.machine = Some(machine);
        self.answer_triggers(h, mode);
        match told {
            Ok(answer) => answer.is_some(),
            Err(fault) => {
                log::warn!("original {}.{name}: {fault:?}", object.class);
                true
            }
        }
    }

    /// Loads the scripts of the room and lets them set the scene.
    pub(in crate::gate) fn open_originals(&mut self, h: &Handle) {
        if self.story.originals.machine.is_some() {
            return;
        }
        let started = std::time::Instant::now();
        let Some(seed) = h.run(|r, _| r.frame_no as u32) else {
            return;
        };
        let Some(mut machine) = cast::machine(h, seed) else {
            return;
        };
        cast::call_names(h);
        let cast = cast::hire(&mut machine, &mut Hand::new(self, h, Mode::Silent), h);
        self.story.originals.machine = Some(machine);
        self.story.originals.cast = cast;
        self.set_switches();
        // The last room may have ended in black. This one's scripts choose their own.
        h.camera_do(|c| c.clear_all_effects());
        let player = self.player_id();
        for i in 0..self.story.originals.cast.len() {
            let Script { key, class, .. } = &self.story.originals.cast[i];
            let (mode, key, engine) = (self.opens(class), *key, engines::is_engine(class));
            let id = h.run(|r, _| r.guid(key)).unwrap_or(0);
            if engine {
                self.tell_script(h, i, mode, ("created", "(I)V"), &[Value::Int(id)]);
            }
            let begun = self.tell_script(
                h,
                i,
                mode,
                ("beginscene", "(II)V"),
                &[Value::Int(player), Value::Int(0)],
            );
            if !begun && !engine && mode == Mode::Life {
                self.tell_script(h, i, mode, ("created", "(I)V"), &[Value::Int(id)]);
            }
        }
        let own = &mut self.story.originals;
        own.asked = None;
        own.path = None;
        own.path_ms = 0;
        own.path_by = None;
        self.crumble(h);
        self.find_moments(h);
        self.mend_no_fence(h);
        self.etrius_fades(h);
        self.first_light(h);
        self.resume_tune(h);
        if log::log_enabled!(log::Level::Debug) {
            let called = h.st().sys.thing.cast.clone();
            let called: Vec<_> = called
                .into_iter()
                .map(|(name, id)| (name, h.run(|r, _| r.index_of(id)).flatten()))
                .collect();
            log::debug!("original: called {called:?}");
        }
        log::debug!(
            "original: {} scripts in {} ms",
            self.story.originals.cast.len(),
            started.elapsed().as_millis()
        );
    }

    /// The person the scripts call the player.
    pub(in crate::gate) fn player_id(&self) -> i32 {
        self.units[..self.team()]
            .iter()
            .find(|u| u.person == Some(Person::Christof))
            .or(self.units.first())
            .map_or(0, |u| u.id)
    }

    /// Timers, arrivals and camera paths of the scripts, once a frame.
    pub(in crate::gate) fn script_timers(&mut self, h: &Handle, dt: u32) {
        self.follow_veil(h, dt);
        let step = dt.min(200) as i32;
        self.wheel_tick(h, step);
        self.rock_tick(h);
        self.passer_tick(h, dt);
        let own = &mut self.story.originals;
        own.dark.0 = own.dark.0.saturating_sub(dt);
        if own.machine.is_none() {
            return;
        }
        let shown = own.path_ms > 0 && own.path_ms <= step;
        own.path_ms = (own.path_ms - step).max(0);
        for t in &mut own.timers {
            t.left -= step;
        }
        for w in &mut own.walks {
            w.left -= step;
        }
        let (mut due, left): (Vec<_>, Vec<_>) = std::mem::take(&mut own.timers)
            .into_iter()
            .partition(|t| t.left <= 0);
        own.timers = left;
        due.sort_by_key(|t| t.left);
        if shown {
            self.path_ends(h);
        }
        for t in due {
            self.ring(h, &t);
        }
        self.walks_end(h);
        self.rounds_tick(h, step);
        self.falls_end(h);
        self.levers_move(h);
        self.follow_script_path(h);
        self.sweep_shards(h, step);
        self.tick_bark(step);
        self.close_counter(h);
        self.tune_ends(h);
        if !self.cinematic() && self.reload.is_none() {
            for id in std::mem::take(&mut self.story.originals.hidden) {
                hand::things(h).clear_render_flags(id, 2);
            }
        }
    }

    /// Tells the script that called for a camera path that it is over.
    fn path_ends(&mut self, h: &Handle) {
        let own = &mut self.story.originals;
        own.path_ms = 0;
        let Some(script) = own.path_by.take() else {
            return;
        };
        let player = self.player_id();
        self.tell_script(
            h,
            (script - SCRIPT) as usize,
            Mode::Scene,
            ("pathended", "(I)V"),
            &[Value::Int(player)],
        );
    }

    /// Runs the rest of a skipped scene at once, so that everybody stands where it leaves them.
    fn hasten(&mut self, h: &Handle) {
        self.story.originals.hushed = true;
        let things = hand::things(h);
        for w in &mut self.story.originals.walks {
            if w.mode == Mode::Scene && w.to.is_none() {
                hand::set_down(&things, w.thing, w.frame);
            }
            w.left = w.left.min(if w.mode == Mode::Scene { 0 } else { w.left });
        }
        // Some scripts repeat themselves for ever.
        for _ in 0..64 {
            let own = &mut self.story.originals;
            own.path = None;
            if !own.pressed.is_empty() {
                self.levers_move(h);
                continue;
            }
            if own.asked.is_some() {
                break;
            }
            if own.path_by.is_some() {
                self.path_ends(h);
                continue;
            }
            if own.walking() {
                self.walks_end(h);
                if !self.story.originals.walking() {
                    continue;
                }
            }
            if self.falls_end(h) {
                continue;
            }
            let own = &mut self.story.originals;
            let next = (0..own.timers.len())
                .filter(|&i| own.timers[i].mode == Mode::Scene && own.timers[i].left <= TAIL)
                .min_by_key(|&i| own.timers[i].left);
            let Some(next) = next else {
                break;
            };
            let next = own.timers.remove(next);
            for t in own.timers.iter_mut().filter(|t| t.mode == Mode::Scene) {
                t.left -= next.left.max(0);
            }
            self.ring(h, &next);
        }
        self.story.originals.hushed = false;
        self.settle_script(h);
    }

    fn ring(&mut self, h: &Handle, t: &Timer) {
        if self.wire_is_dead(h, t) {
            return;
        }
        let mut args = vec![Value::Int(t.id)];
        args.extend(t.args.map(Value::Float));
        self.tell_script(
            h,
            (t.script - SCRIPT) as usize,
            t.mode,
            ("timer", "(IFFFF)V"),
            &args,
        );
    }

    /// Someone who spoke on the way has arrived: the rest of the line is filmed like any other.
    pub(super) fn walker_stands(&mut self, h: &Handle, id: i32) {
        let Some(talk) = &self.story.talk else {
            return;
        };
        let left = talk.timer;
        if talk.waiting || talk.delay || left < 1500 || self.story.track.is_some() {
            return;
        }
        let (actor, listener) = self.speaker(talk);
        if h.run(|r, _| r.guid(actor)) != Some(id) {
            return;
        }
        if let Some(cast) = self.cast(h, actor, listener) {
            // The view that went along would last for the whole line.
            h.camera(|cam, _| cam.begin_cutscene());
            self.film(h, &cast, left, Beat::Line);
        }
    }

    /// Tells the scripts who has died in their scene. True when somebody has.
    fn falls_end(&mut self, h: &Handle) -> bool {
        let fallen = std::mem::take(&mut self.story.originals.fallen);
        let by = self.player_id();
        for id in &fallen {
            self.tell_captors(h, Mode::Scene, "killed", [*id, by]);
        }
        !fallen.is_empty()
    }

    /// Tells every script that watches a thing what has happened to it.
    fn tell_captors(&mut self, h: &Handle, mode: Mode, event: &str, [thing, other]: [i32; 2]) {
        let heard: Vec<_> = (self.story.originals.captures.iter())
            .filter(|((_, captured), _)| *captured == thing)
            .map(|((script, _), value)| (*script, *value))
            .collect();
        for (script, value) in heard {
            self.tell_script(
                h,
                (script - SCRIPT) as usize,
                mode,
                (event, "(III)V"),
                &[Value::Int(thing), Value::Int(other), Value::Int(value)],
            );
        }
    }

    /// Plays a camera path that a script called for outside of a line.
    fn follow_script_path(&mut self, h: &Handle) {
        if let Some((name, speed)) = self.story.originals.path.take()
            && reel::camera(h, &name, speed)
        {
            self.story.track = Some(name.into());
            self.back_on_marks(h);
            if self.subtitled() {
                self.story.lens.interrupted();
            }
        }
    }

    /// Lets the script open its conversation: marks, music, first poses.
    pub(super) fn script_starts(&mut self, h: &Handle, cue: Cue) {
        self.open_originals(h);
        let own = &mut self.story.originals;
        own.waited = 0;
        own.led = None;
        own.asked = None;
        own.eye = eye::Eye::default();
        own.path = None;
        own.path_ms = 0;
        own.path_by = None;
        own.said = None;
        own.current = None;
        own.staged = false;
        own.timers.retain(|t| t.mode != Mode::Scene);
        match cue {
            Cue::FirstFeed => self.passer_comes(h),
            Cue::AfterFeed => self.passer_leaves(h),
            Cue::Locket => self.locket_in_hand(h),
            _ => (),
        }
        let file = cue.file();
        self.call_guest(h, file);
        let own = &mut self.story.originals;
        let Some((script, name, kind)) = own.starter(file) else {
            log::debug!("original: nobody starts {file}");
            return;
        };
        own.current = Some((script, file));
        own.starting = true;
        if cue == Cue::Ahzra {
            self.hide_ahzra(h, true);
        }
        let own = &mut self.story.originals;
        let class = own.cast[script].class.clone();
        let marks = own
            .machine
            .as_mut()
            .and_then(|m| m.class(&class))
            .map_or_else(Vec::new, |c| cast::marks_before(&c, &name));
        let marks = marks.into_iter().map(|m| self.campaign.flag(m));
        let marks: Vec<_> = marks.collect();
        self.campaign.journey.story.marks.extend(marks);
        let player = self.player_id();
        let own = &self.story.originals;
        let event = cast::event_of(file).filter(|(_, event, _)| *event == name);
        let args: Vec<_> = if let Some((_, _, thing)) = event {
            let thing = if thing.is_empty() {
                h.run(|r, _| r.guid(own.cast[script].key)).unwrap_or(0)
            } else {
                own.thing_of(script, thing)
            };
            if name == "timer" {
                // The last of the timers that lead up to the collapse in the convent.
                vec![Value::Int(6)]
            } else {
                vec![
                    Value::Int(thing),
                    Value::Int(player),
                    Value::Int(own.value_of(script, thing)),
                ]
            }
        } else {
            vtm_script::playback::arguments(&kind)
                .iter()
                .enumerate()
                .map(|(i, k)| match (*k, i) {
                    ("F", _) => Value::Float(0.),
                    ("I", 0) => Value::Int(player),
                    ("I" | "Z", _) => Value::Int(0),
                    _ => Value::Null,
                })
                .collect()
        };
        log::debug!("original: {class}.{name} starts {file}");
        self.tell_script(h, script, Mode::Scene, (&name, &kind), &args);
        self.story.originals.starting = false;
        self.story.originals.asked = None;
    }

    /// Brings in the script of a thing the company carries, when a conversation is about it.
    fn call_guest(&mut self, h: &Handle, file: &str) {
        let own = &mut self.story.originals;
        let Some(class) = cast::guest_of(file).filter(|c| own.script_of(c).is_none()) else {
            return;
        };
        let Some(mut machine) = own.machine.take() else {
            return;
        };
        let made = machine.make(&mut Hand::new(self, h, Mode::Silent), class, vec![]);
        let own = &mut self.story.originals;
        own.machine = Some(machine);
        let Ok(object) = made else {
            return;
        };
        let script = own.cast.len();
        let person = class.strip_prefix("player_");
        let guid = person.and_then(|name| {
            let mut team = self.units[..self.team()].iter();
            team.find(|u| {
                u.person
                    .is_some_and(|p| p.name().eq_ignore_ascii_case(name))
            })
        });
        let guid = guid.map_or(SCRIPT + script as i32, |u| u.id);
        object.set("guid", Value::Int(guid));
        let own = &mut self.story.originals;
        own.cast.push(Script {
            key: usize::MAX,
            class: class.into(),
            object,
        });
        let args = [0, self.player_id(), 0].map(Value::Int);
        if person.is_some() {
            self.tell_script(h, script, Mode::Silent, ("beginscene", "(II)V"), &args[..2]);
        } else {
            self.tell_script(h, script, Mode::Silent, ("pickup", "(III)Z"), &args);
        }
    }

    /// Tells the script that a line has begun. Returns the camera path it asks for.
    pub(super) fn script_line(
        &mut self,
        h: &Handle,
        at: (usize, usize),
        speaker: i32,
    ) -> Option<(String, f32)> {
        self.story.originals.current?;
        self.story.originals.eye.blink();
        self.script_node(h, at, speaker);
        self.story.originals.path.take()
    }

    /// The original tells its script of every answer in the moment it is offered. People go on with what they do
    /// while the hero thinks, and Christof takes the heart into his hand before he decides about it.
    pub(super) fn script_offers(
        &mut self,
        h: &Handle,
        (event, nodes): (usize, Range<usize>),
        chooser: i32,
    ) {
        self.story.originals.eye.blink();
        for node in nodes {
            self.script_node(h, (event, node), chooser);
        }
        // Whoever decides is filmed by the Gate itself.
        self.story.originals.path = None;
    }

    fn script_node(&mut self, h: &Handle, (event, node): (usize, usize), speaker: i32) {
        let Some((script, _)) = self.story.originals.current else {
            return;
        };
        let player = self.player_id();
        self.tell_script(
            h,
            script,
            Mode::Scene,
            ("convreached", "(IIIII)V"),
            &[
                Value::Int(player),
                Value::Int(event as i32),
                Value::Int(node as i32),
                Value::Int(3000),
                Value::Int(speaker),
            ],
        );
    }

    /// Tells the script that the last line is over. True while it still has something to show.
    pub(super) fn script_ends(
        &mut self,
        h: &Handle,
        cue: Cue,
        branch: &[u8],
        result: i32,
        skipped: bool,
    ) -> bool {
        let Some((script, _)) = self.story.originals.current.take() else {
            return false;
        };
        let own = &mut self.story.originals;
        own.hushed = skipped;
        own.path_ms = 0;
        own.path_by = None;
        own.released = false;
        let player = self.player_id();
        self.tell_script(
            h,
            script,
            Mode::Scene,
            ("convended", "(IZI)V"),
            &[Value::Int(player), Value::Int(0), Value::Int(result)],
        );
        let own = &mut self.story.originals;
        if OURS.contains(&cue) {
            own.timers.retain(|t| t.mode != Mode::Scene);
        }
        own.staged = own.closes();
        if skipped {
            self.hasten(h);
            return false;
        }
        self.follow_script_path(h);
        if !self.story.originals.closes() {
            return false;
        }
        let own = &mut self.story.originals;
        let ms = own.tail();
        own.closing = Some(Closing {
            cue,
            branch: branch.to_vec(),
            result,
            ms: 0,
        });
        self.film_ending(cue, ms);
        true
    }

    /// Stops what the script began and has not finished.
    fn settle_script(&mut self, h: &Handle) {
        let own = &mut self.story.originals;
        own.timers.retain(|t| t.mode != Mode::Scene);
        own.walks.retain(|w| w.mode != Mode::Scene);
        own.path = None;
        own.path_ms = 0;
        own.path_by = None;
        own.said = None;
        own.held = false;
        let posed: Vec<_> = own.posed.drain().collect();
        for id in posed {
            Animation::stop_action(h, id);
        }
        h.camera_do(|c| c.clear_all_effects());
    }

    /// Runs the last moves after a conversation. True while they last.
    pub(super) fn script_closes(&mut self, h: &Handle, dt: u32, skip: bool) -> bool {
        let Some(closing) = &mut self.story.originals.closing else {
            return false;
        };
        closing.ms += dt;
        let over = skip || closing.ms > LONGEST;
        if !over && self.story.originals.closes() {
            return true;
        }
        let Some(c) = self.story.originals.closing.take() else {
            return false;
        };
        if over {
            self.hasten(h);
        }
        self.release_shot(h);
        self.finish_talk(h, c.cue, &c.branch, c.result);
        true
    }

    /// Whether the next conversation should wait for the script that leads up to it.
    pub(super) fn script_waits(&mut self, h: &Handle, cue: Cue, dt: u32, skip: bool) -> bool {
        let own = &mut self.story.originals;
        if own.waited < pause_before(cue) && !skip {
            own.waited += dt.max(1);
            return true;
        }
        let called = own
            .asked
            .as_deref()
            .is_some_and(|a| hand::same_file(a, cue.file()));
        let quiet = self.script_pauses(cue);
        let own = &mut self.story.originals;
        if !quiet && (called || !own.lingers() && !own.walking()) {
            // The first words of the awakening are spoken over the water.
            self.story.water_continues = cue == Cue::Awaken && own.path_ms > 0;
            return false;
        }
        own.waited += dt;
        if skip || own.waited > PATIENCE {
            self.hasten(h);
            return false;
        }
        true
    }
}
