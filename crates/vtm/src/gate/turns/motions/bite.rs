//! A bite between two people in the order of the original: seized from behind, drunk from, let go.
//!
//! This is the picture alone. The rules, the dice, the places and the facing of the fight know nothing
//! of it. Whoever does something else meanwhile leaves the pair at once, and the other one is let go.
use super::*;
use vtm_game::ai::AiWorld;

/// Milliseconds until a body has its back to the biter, and until it looks at the fight again.
const SPUN: f64 = 200.;
const BACK: f64 = 350.;
/// The pace these clips were made for.
const FPS: f32 = 30.;
/// A part is over this many pictures before its clips are, and the next ones flow out of them.
const SEAM: f32 = 2.;
/// Whoever is this far from their place has walked off.
const LEFT: f32 = 1.;

type Words = &'static [&'static str];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Seized,
    Drunk,
    Freed,
    /// The bitten died of it. The body falls by itself.
    Killed,
    /// The teeth met nothing.
    Missed,
}

impl Part {
    /// The clips of the biter and of the bitten, the best one first.
    fn clips(self) -> [Words; 2] {
        match self {
            Self::Seized => [&["feed"], &["embraced"]],
            Self::Drunk => [&["feeding"], &["draining"]],
            Self::Freed => [&["feedrelease"], &["feedreleased"]],
            Self::Killed => [&["feederdrained", "feedrelease"], &[]],
            Self::Missed => [&["feedfailed", "feedrelease"], &[]],
        }
    }

    /// What is heard from each of them. A set has the kiss under one name or the other.
    fn sounds(self) -> [Words; 2] {
        match self {
            Self::Seized => [&["kiss", "kissattack"], &[]],
            Self::Drunk => [&["suck"], &["bloodpointdrain"]],
            Self::Freed | Self::Killed => [&["detach"], &[]],
            Self::Missed => [&[], &[]],
        }
    }
}

/// The shortest way from one direction to another, in degrees.
fn way(from: f64, to: f64) -> f64 {
    (to - from + 180.).rem_euclid(360.) - 180.
}

fn yaw(h: &Handle, id: i32) -> Option<f64> {
    h.on(id, |r, i, _| r.sim.things[i].yaw)
}

/// The body of the bitten, turned round for the bite and back again.
struct Turn {
    /// Where it looked before it was seized, and where it looks with its back to the biter.
    home: f64,
    back: f64,
    from: f64,
    to: f64,
    share: f64,
    /// Where it was left. If it looks elsewhere now, the fight has turned it and is right.
    last: f64,
}

impl Turn {
    fn new(home: f64, now: f64, back: f64) -> Self {
        Self {
            home,
            back,
            from: now,
            to: back,
            share: 0.,
            last: now,
        }
    }

    fn holds(&self, h: &Handle, id: i32) -> bool {
        yaw(h, id).is_some_and(|now| way(self.last, now).abs() < 0.05)
    }

    fn put(&mut self, h: &Handle, id: i32, to: f64) {
        h.set_yaw(id, to.rem_euclid(360.) as f32);
        self.last = yaw(h, id).unwrap_or(to);
    }

    /// One picture of it. False once there is nothing more to turn.
    fn tick(&mut self, h: &Handle, id: i32, held: bool, dt: u32) -> bool {
        if !self.holds(h, id) {
            return false;
        }
        let goal = if held { self.back } else { self.home };
        if self.to != goal {
            (self.from, self.to, self.share) = (self.last, goal, 0.);
        }
        let long = if held { SPUN } else { BACK };
        self.share = (self.share + f64::from(dt) / long).min(1.);
        let smooth = self.share * self.share * (3. - 2. * self.share);
        self.put(h, id, self.from + way(self.from, self.to) * smooth);
        held || self.share < 1.
    }

    /// The end of it without the way there.
    fn end(mut self, h: &Handle, id: i32, to: f64) {
        if self.holds(h, id) {
            self.put(h, id, to);
        }
    }
}

pub(in crate::gate) struct Bite {
    /// The biter and the bitten, and where they stood.
    pair: [i32; 2],
    at: [Pos; 2],
    part: Part,
    drinks: bool,
    /// The bitten has the clips for it as well. A rat does not and keeps its own reaction.
    both: bool,
    /// The clip each of them plays. Nothing once it is over or they do something else.
    clips: [Option<Vec<u8>>; 2],
    /// The picture the biter's clip was at. A clip that starts again is another bite.
    seen: f32,
    /// Sounds that wait until that mouth is free.
    heard: [Words; 2],
    /// What the biter says afterwards.
    word: Option<acoustics::Line>,
    turn: Option<Turn>,
}

/// What one of the two does now. A running clip has a picture and a length.
#[derive(Clone, Copy)]
enum Side {
    Gone,
    Over,
    Runs(f32, f32),
}

/// The action clip of a figure: its name, its picture and its length.
fn playing(h: &Handle, id: i32) -> Option<(Vec<u8>, f32, f32)> {
    h.on(id, |r, i, _| {
        let l = r.anims[i].as_ref()?.player.layer(LayerId::Action)?;
        Some((l.clip.name.clone(), l.frame, l.clip.duration()))
    })?
}

/// Whether a figure plays one of the clips its own set has for this word.
fn does(h: &Handle, id: i32, word: &str) -> bool {
    h.on(id, |r, i, _| {
        let a = r.anims[i].as_ref()?;
        let name = &a.player.layer(LayerId::Action)?.clip.name;
        let list = a.set.as_ref()?.run(body_key(word)?, false);
        Some((list.iter()).any(|e| e.clip_name().eq_ignore_ascii_case(name)))
    })
    .flatten()
    .unwrap_or(false)
}

/// Starts a clip of the pair, with empty hands.
fn join(h: &Handle, id: i32, words: &[&str]) -> Option<Vec<u8>> {
    cue(h, id, words)?;
    h.on(id, |r, i, _| {
        let l = r.anims[i].as_ref()?.player.layer(LayerId::Action)?;
        let name = l.clip.name.clone();
        r.scene.action_gear.insert(i, (name.clone(), None));
        Some(name)
    })?
}

/// The clip goes on from this picture at its own pace.
fn picture(h: &Handle, id: i32, frame: f32) {
    h.on(id, |r, i, _| {
        let a = r.anims[i].as_mut();
        if let Some(l) = a.and_then(|a| a.player.layer_mut(LayerId::Action)) {
            l.frame = frame.clamp(0., (l.clip.duration() - 1.).max(0.));
            l.speed = FPS;
        }
    });
}

impl Bite {
    /// Both go on with the next part, as far as they are still in it.
    fn begin(&mut self, h: &Handle, part: Part) {
        (self.part, self.seen, self.heard) = (part, 0., part.sounds());
        for (k, words) in part.clips().into_iter().enumerate() {
            if self.clips[k].is_some() {
                self.clips[k] = join(h, self.pair[k], words);
            }
        }
    }

    fn side(&mut self, h: &Handle, k: usize, u: Option<&Unit>) -> Side {
        let Some(name) = self.clips[k].as_ref() else {
            return Side::Gone;
        };
        let now = playing(h, self.pair[k]);
        let ours =
            (now.as_ref()).is_some_and(|(n, f, _)| n == name && (k > 0 || f + 1. >= self.seen));
        let side = match (u, now) {
            (None, _) => Side::Gone,
            (Some(u), _) if distance(u.at, self.at[k]) > LEFT => {
                // Nobody walks in the pose of a bite.
                if ours {
                    h.on(self.pair[k], |r, i, _| stop_pose(r, i));
                }
                Side::Gone
            }
            (_, None) => Side::Over,
            (_, Some((_, frame, long))) if ours => Side::Runs(frame, long),
            _ => Side::Gone,
        };
        match side {
            Side::Gone => self.clips[k] = None,
            Side::Runs(frame, _) if k == 0 => self.seen = frame,
            _ => {}
        }
        side
    }

    /// A scene begins. Everybody stands as before.
    fn stop(&mut self, h: &Handle) {
        for k in 0..2 {
            let now = playing(h, self.pair[k]).map(|(name, ..)| name);
            if now.is_some() && now == self.clips[k] {
                h.on(self.pair[k], |r, i, _| stop_pose(r, i));
            }
        }
        if let Some(t) = self.turn.take() {
            let to = if self.part == Part::Killed {
                t.back
            } else {
                t.home
            };
            t.end(h, self.pair[1], to);
        }
    }
}

impl Gate {
    /// Whether this attack is a bite with sounds of its own. No blow is heard then.
    pub(in crate::gate) fn bites_aloud(&self, h: &Handle, who: usize, kind: Attack) -> bool {
        matches!(kind, Attack::Bite | Attack::Feed(_)) && does(h, self.units[who].id, "feed")
    }

    /// The bite has landed or failed. `taken` is what was drunk, and nothing when the bite did not hold.
    pub(in crate::gate) fn feeding_pose(
        &mut self,
        h: &Handle,
        who: usize,
        to: usize,
        kind: Attack,
        taken: Option<u8>,
    ) {
        if !matches!(kind, Attack::Bite | Attack::Feed(_)) {
            return;
        }
        let ours = who < self.team();
        let (a, b) = (&self.units[who], &self.units[to]);
        let drinks = matches!(kind, Attack::Feed(_)) && taken.is_some_and(|n| n > 0);
        let word = match taken {
            Some(_) if !b.alive() => ours.then_some(match humanity::innocent(b.kind) {
                Some(_) if a.person.is_some() => acoustics::Line::Innocent,
                _ => acoustics::Line::Drained,
            }),
            _ => drinks.then_some(match self.vitae_of(who).filter(|_| ours) {
                Some(v) if v.pool >= v.limits().0 => acoustics::Line::Sated,
                _ => acoustics::Line::Fed,
            }),
        };
        // A blow in the teeth keeps its own clip, and some sets have no bite.
        if !a.alive() || !does(h, a.id, "feed") {
            if let Some(line) = word.filter(|_| a.alive()) {
                self.sound.voices.ask(a, line);
            }
            return;
        }
        let (pair, at) = ([a.id, b.id], [a.at, b.at]);
        let part = match taken {
            None => Part::Missed,
            Some(_) if b.alive() => Part::Seized,
            Some(_) => Part::Killed,
        };
        let mut held = None;
        for old in &mut self.bites {
            if old.pair[0] == pair[0] {
                // Whoever was held before is let go.
                (old.clips[0], old.word) = (None, None);
            }
            if part != Part::Missed && old.pair[1] == pair[1] {
                // The next one takes over what was seized.
                old.clips[1] = None;
                held = old.turn.take().filter(|t| t.holds(h, pair[1])).or(held);
            }
        }
        let mut now = Bite {
            pair,
            at,
            part,
            drinks,
            both: false,
            clips: [None, None],
            seen: 0.,
            heard: part.sounds(),
            word,
            turn: None,
        };
        if part == Part::Seized {
            let Some((name, frame, _)) = playing(h, pair[0]) else {
                return;
            };
            now.clips = [Some(name), join(h, pair[1], part.clips()[1])];
            now.both = now.clips[1].is_some();
            now.seen = frame;
            picture(h, pair[0], frame);
            if now.both {
                picture(h, pair[1], frame);
            }
        } else {
            now.clips[0] = join(h, pair[0], part.clips()[0]);
        }
        let falls = part == Part::Killed && does(h, pair[1], "deathdrained");
        if (now.both || falls)
            && let (Some(me), Some(back)) = (yaw(h, pair[1]), yaw(h, pair[0]))
        {
            let home = held.map_or(me, |t: Turn| t.home);
            now.turn = Some(Turn::new(home, me, back));
        }
        self.bites.push(now);
    }

    /// One picture of every bite.
    pub(in crate::gate) fn bite_tick(&mut self, h: &Handle, dt: u32) {
        if self.bites.is_empty() {
            return;
        }
        let over = self.cinematic() || self.reload.is_some();
        let mut bites = std::mem::take(&mut self.bites);
        bites.retain_mut(|b| {
            if over {
                b.stop(h);
            }
            !over && self.bite_goes_on(h, b, dt)
        });
        self.bites = bites;
    }

    fn bite_goes_on(&mut self, h: &Handle, b: &mut Bite, dt: u32) -> bool {
        let who = (b.pair).map(|id| self.units.iter().position(|u| u.id == id && u.alive()));
        let sides = [0, 1].map(|k| b.side(h, k, who[k].map(|i| &self.units[i])));
        let before = b.part;
        if matches!(b.part, Part::Seized | Part::Drunk) {
            let over = match sides[0] {
                Side::Runs(frame, long) => frame >= long - SEAM,
                Side::Gone | Side::Over => true,
            };
            if b.both && b.clips.iter().any(Option::is_none) {
                b.begin(h, Part::Freed);
            } else if over {
                let more = b.part == Part::Seized && b.drinks;
                b.begin(h, if more { Part::Drunk } else { Part::Freed });
            }
        } else {
            for (clip, side) in b.clips.iter_mut().zip(&sides) {
                if matches!(side, Side::Over) {
                    *clip = None;
                }
            }
        }
        if b.part == before
            && let [Side::Runs(frame, _), Side::Runs(..)] = sides
        {
            picture(h, b.pair[1], frame);
        }
        let quiet = self.silence();
        for (k, unit) in who.into_iter().enumerate() {
            let there = unit.filter(|_| b.clips[k].is_some() && !quiet);
            if !b.heard[k].is_empty() && there.is_none_or(|i| self.bite_heard(h, i, b.heard[k])) {
                b.heard[k] = &[];
            }
        }
        if let Some(line) = b.word
            && (matches!(b.part, Part::Freed | Part::Killed) || b.clips[0].is_none())
        {
            // First the breath, then the word.
            let waits = b.clips[0].is_some()
                && (!b.heard[0].is_empty() || h.spoken_line_refuses(b.pair[0]));
            if !waits {
                if let Some(i) = who[0] {
                    self.sound.voices.ask(&self.units[i], line);
                }
                b.word = None;
            }
        }
        let killed = b.part == Part::Killed;
        let held = killed || b.clips[1].is_some();
        if let Some(t) = &mut b.turn
            && (!(killed || who[1].is_some())
                || !t.tick(h, b.pair[1], held, dt)
                || killed && t.share >= 1.)
        {
            b.turn = None;
        }
        b.turn.is_some() || b.word.is_some() || b.clips.iter().any(Option::is_some)
    }

    /// The dead lie as the bite left them. Their place is written down next.
    pub(in crate::gate) fn settle_bites(&mut self, h: &Handle) {
        for b in self.bites.iter_mut().filter(|b| b.part == Part::Killed) {
            if let Some(t) = b.turn.take() {
                let to = t.back;
                t.end(h, b.pair[1], to);
            }
        }
    }
}
