//! Plays the plan of a line. The words decide who looks where, who turns, who
//! gestures and who walks up to somebody, and this file does it with the
//! bodies of the room.
use super::heads::Eyes;
use super::moves::{Moves, Places, Spot};
use super::*;
use crate::game::Running;
use std::collections::HashMap;

use vtm_game::rpg::conversation::performance::{self, Act, Clip, Deed, Look, gestures};

/// A body that is turned away less than this leaves the look to the head.
const NECK: f32 = 35.;
/// What the head keeps for itself after a turn.
const REST: f32 = 16.;
/// Somebody listens this long over the shoulder before the body follows.
const PATIENCE: u32 = 1100;
/// The fades between the calm motions of a talk are slower than in a fight.
const CALM: f32 = 0.5;
/// Lines from one walk up to the next.
const STEPS: u32 = 3;
/// A walk that begins this early is planned before the camera looks for a take.
const EARLY: u32 = 900;
/// Two people need this much room.
const ROOM: f32 = 84.;

/// A gesture that belongs to the talk.
struct Own {
    clip: Vec<u8>,
    to: f32,
}

#[derive(Default)]
pub(in crate::gate) struct Play {
    deeds: Vec<Deed>,
    next: usize,
    now: u32,
    /// Runs through the whole scene, for the small movements.
    clock: u32,
    /// An original staging moves the bodies in this line.
    staged: bool,
    /// A track of the original is still to come in this talk.
    awaited: bool,
    eyes: HashMap<usize, Eyes>,
    own: HashMap<usize, Own>,
    recent: HashMap<usize, Vec<&'static str>>,
    moves: Moves,
    /// Who walked in this line before the camera saw it, and when that begins.
    walked: Vec<(usize, u32)>,
    /// Lines since the last walk. None before the first one.
    since_walk: Option<u32>,
    /// The first line of the talk has placed everybody.
    pub(super) begun: bool,
    /// Where people stood before they walked up to somebody, and where they were sent.
    homes: HashMap<usize, (Pos, Pos)>,
    /// The company is not where the rules have it.
    pub(super) spread: bool,
    /// People who gave up their fighting stance until the scene is over.
    pub(super) relaxed: Vec<(i32, usize)>,
}

/// Whoever still stands where a walk of the talk has ended is home again.
fn go_home(r: &mut Running, homes: HashMap<usize, (Pos, Pos)>) {
    for (key, (home, sent)) in homes {
        if !r.gone[key] && distance(r.world.things[key].position, sent) < 2. {
            world::place(r, key, home);
        }
    }
}

fn seed(text: &str, line: usize) -> u32 {
    text.bytes().fold(0x811c_9dc5 ^ line as u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// A place between two people for the one who walks up. None if they stand well.
fn up_to(from: Pos, to: Pos) -> Option<Pos> {
    let far = (to[0] - from[0]).hypot(to[1] - from[1]);
    let rest = match far {
        d if d > 210. => (d - 95.).max(150.),
        d if d > 142. => 112.,
        _ => return None,
    };
    (far < 900.).then(|| nav::mix(from, to, 1. - rest / far))
}

impl Gate {
    /// Remembers where everybody is, before a line places them.
    pub(in crate::gate) fn places_before(&mut self, h: &Handle) -> Places {
        let play = &mut self.story.acts;
        let (still, places) = h
            .run(|r, _| (play.moves.settle(r), moves::places(r)))
            .unwrap_or_default();
        play.walked.clear();
        self.stand_still(h, &still);
        places
    }

    /// The camera has seen where everybody ends. Now they go there.
    pub(in crate::gate) fn ease_places(&mut self, h: &Handle, before: &Places) {
        let play = &mut self.story.acts;
        // Nobody sees how a scene is set up.
        if !std::mem::replace(&mut play.begun, true) {
            return;
        }
        h.run(|r, _| {
            for (key, to) in moves::places(r) {
                let Some(&from) = before.get(&key) else {
                    continue;
                };
                let walked = play.walked.iter().find(|w| w.0 == key).map(|w| w.1);
                // The scene itself has put this person elsewhere.
                if distance(from.at, to.at) > 1. && walked.is_none() {
                    continue;
                }
                play.moves.start(key, from, to, walked.unwrap_or(0));
                if play.moves.moves(key) {
                    moves::put(r, key, from);
                }
            }
        });
    }

    /// Makes the plan of a line. The camera learns who is named in it.
    pub(in crate::gate) fn plan_line(
        &mut self,
        h: &Handle,
        talk: &Talk,
        (actor, listener): (usize, usize),
        ms: u32,
        staged: bool,
    ) {
        let play = &mut self.story.acts;
        play.deeds.clear();
        (play.next, play.now, play.staged) = (0, 0, staged);
        play.awaited = angles::to_come(talk.cue, talk.delivered_node());
        play.since_walk = play.since_walk.map(|n| n.saturating_add(1));
        let cast = self.story.players.keys();
        self.story.acts.eyes.retain(|k, _| cast.contains(k));
        // Letters and books are read by nobody in the room.
        if matches!(talk.cue, Cue::AnezkaLetter | Cue::Document(_)) {
            return;
        }
        let seen = h.run(|r, _| {
            let t = &r.world.things[actor];
            let bones = r.anims[actor].as_ref().map_or(0, |a| a.player.bone_count());
            (!r.gone[actor] && t.model.is_some())
                .then(|| (names::stem(t.model.as_deref().unwrap_or_default()), bones))
        });
        let Some((model, bones)) = seen.flatten() else {
            return;
        };
        let names = self.who_is_called(h, talk, actor);
        let others = cast
            .iter()
            .filter(|&&k| k != actor && k != listener)
            .map(|&k| k as u32)
            .collect::<Vec<_>>();
        let team = self.units[..self.team()]
            .iter()
            .filter(|u| u.alive())
            .map(|u| u.key)
            .collect::<Vec<_>>();
        let friends = if team.contains(&actor) {
            team.iter()
                .filter(|&&k| k != actor)
                .map(|&k| k as u32)
                .collect::<Vec<_>>()
        } else {
            talk.voices()
                .iter()
                .map(|v| self.voice(talk.cue, v).0)
                .filter(|k| *k != actor && !team.contains(k))
                .map(|k| k as u32)
                .collect()
        };
        let words = &self.story.lens.words;
        let Some(reading) = &words.reading else {
            return;
        };
        let play = &mut self.story.acts;
        let recent = play.recent.entry(actor).or_default();
        let plan = performance::plan(&performance::Scene {
            text: &talk.text,
            reading,
            ms,
            speaker: actor as u32,
            listener: (listener != actor).then_some(listener as u32),
            others: &others,
            names: &names,
            friends: &friends,
            next: words.next.map(|k| k as u32),
            gestures: gestures::of(&model, bones),
            recent,
            seed: seed(&talk.text, talk.line),
        });
        self.story.lens.words.mentions = plan
            .named
            .iter()
            .map(|&(at, who)| (at, ThingId(who)))
            .collect();
        self.story.acts.deeds = plan.deeds;
        self.walk_early(h);
    }

    /// Somebody who walks up at once has already arrived for the camera.
    fn walk_early(&mut self, h: &Handle) {
        let early = self.story.acts.deeds.iter().find_map(|d| match d.act {
            Act::Approach(to) if d.at <= EARLY => Some((d.at, d.who as usize, to as usize)),
            _ => None,
        });
        let Some((at, who, to)) = early else { return };
        let Some((from, goal)) = self.way_up(h, who, to) else {
            return;
        };
        self.send(h, who, from.at, goal.at);
        h.run(|r, _| moves::put(r, who, goal));
        self.story.acts.walked.push((who, at));
    }

    /// Remembers a walk, so that everybody is back when the scene is over.
    fn send(&mut self, _: &Handle, who: usize, from: Pos, to: Pos) {
        let member = self.units[..self.team()].iter().any(|u| u.key == who);
        let play = &mut self.story.acts;
        play.since_walk = Some(0);
        play.spread |= member;
        play.homes.entry(who).or_insert((from, to)).1 = to;
    }

    /// A track of the original begins. It shows people where the scene has put them, and somebody
    /// who has walked up to another may stand right before its lens. The cut hides the way back.
    pub(in crate::gate) fn back_on_marks(&mut self, h: &Handle) {
        let play = &mut self.story.acts;
        if play.homes.is_empty() {
            return;
        }
        let homes = std::mem::take(&mut play.homes);
        let still = h.run(|r, _| {
            let still = play.moves.settle(r);
            go_home(r, homes);
            still
        });
        self.stand_still(h, &still.unwrap_or_default());
    }

    /// Where `who` stands now, and where after walking up to `to`.
    fn way_up(&self, h: &Handle, who: usize, to: usize) -> Option<(Spot, Spot)> {
        let play = &self.story.acts;
        let soon = play.since_walk.is_some_and(|n| n < STEPS);
        // The original camera shows a place and not a person who walks.
        if play.staged || play.awaited || soon || !self.subtitled() {
            return None;
        }
        if !self.story.players.plays(who) {
            return None;
        }
        if self.scripted(h, who) || self.scripted(h, to) {
            return None;
        }
        let (from, there, people) = h.run(|r, _| {
            let people = moves::places(r)
                .into_iter()
                .filter(|p| p.0 != who && p.0 != to)
                .map(|p| p.1.at)
                .collect::<Vec<_>>();
            Some((moves::spot(r, who)?, r.world.things[to].position, people))
        })??;
        let goal = up_to(from.at, there)?;
        let floor = self.map.pan_floor(from.at, goal);
        let free = distance(floor, goal) < 24.
            && self.map.sight(h, from.at, floor)
            && people.iter().all(|&p| distance(p, floor) > ROOM);
        free.then(|| {
            let yaw = moves::towards(floor, there);
            (from, Spot { at: floor, yaw })
        })
    }

    /// A pause of the script, or the hero looks for an answer.
    pub(in crate::gate) fn wait_for_answer(&mut self, talk: &Talk) {
        let pair = talk.waiting.then(|| self.speaker(talk));
        let play = &mut self.story.acts;
        play.deeds.clear();
        play.next = 0;
        let Some((a, b)) = pair else { return };
        let hero = self
            .units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
            .map_or(a, |u| u.key);
        let other = if a == hero { b } else { a };
        for key in self.story.players.keys() {
            let to = if key == hero { other } else { hero };
            let look = Look::Person(to as u32);
            self.story.acts.eyes.insert(key, Eyes::new(look, 0.8));
        }
    }

    /// One frame of everybody who has a part.
    pub(in crate::gate) fn play_parts(&mut self, h: &Handle, dt: u32) {
        let play = &mut self.story.acts;
        play.clock = play.clock.wrapping_add(dt);
        let speaks = self
            .story
            .talk
            .as_ref()
            .is_some_and(|t| !t.waiting && !t.delay);
        if self.story.talk.is_none() {
            play.eyes.clear();
        }
        if speaks {
            play.now = play.now.saturating_add(dt);
            while let Some(&deed) = self.story.acts.deeds.get(self.story.acts.next)
                && deed.at <= self.story.acts.now
            {
                self.story.acts.next += 1;
                self.do_deed(h, deed);
            }
        }
        self.end_gestures(h);
        self.follow_looks(h, dt);
        let room = self.campaign.journey.room;
        let play = &mut self.story.acts;
        let feet = h.run(|r, _| {
            let feet = play.moves.step(r, dt);
            let own = &play.own;
            heads::aim(r, &play.eyes, room, play.clock, |key, clip| {
                own.get(&key).is_some_and(|o| o.clip == clip)
            });
            feet
        });
        let Some(feet) = feet else { return };
        for key in feet.off {
            if let Some(id) = self.story.players.id(key) {
                self.stop_gesture(h, key);
                world::stroll(h, id);
            }
        }
        self.stand_still(h, &feet.still);
        self.stay_calm(h);
    }

    /// A weapon that is taken away or a part of a script may set somebody on guard again
    /// in the middle of a scene.
    fn stay_calm(&mut self, h: &Handle) {
        let story = &self.story;
        let cast = story.players.cast.iter().map(|p| (p.id, p.key));
        let calm: Vec<_> = cast.chain(story.acts.relaxed.iter().copied()).collect();
        for (id, key) in calm {
            if h.run(|r, _| on_guard(r, key)) != Some(true) || self.scripted(h, key) {
                continue;
            }
            if self.story.players.speaking == Some(id) && h.has_motion(id, MOTION_TALK) {
                ConvWorld::play_motion(h, id, MOTION_TALK, MOTION_SPEED);
            } else {
                listen(h, id);
            }
            stagger(h, key);
        }
    }

    fn do_deed(&mut self, h: &Handle, deed: Deed) {
        let who = deed.who as usize;
        match deed.act {
            Act::Look(look, pace) => {
                self.story.acts.eyes.insert(who, Eyes::new(look, pace));
            }
            Act::Head(step, strength) => {
                h.run(|r, _| {
                    let look = r.gazes.entry(who).or_default();
                    look.gaze.start(step, strength);
                });
            }
            Act::Turn(to) => self.turn_to(h, who, to as usize),
            Act::Gesture(clip) => self.play_gesture(h, who, clip),
            Act::Rest => self.stop_gesture(h, who),
            Act::Approach(to) => {
                // An early walk is already on its way.
                if self.story.acts.walked.iter().any(|w| w.0 == who) {
                    return;
                }
                if let Some((from, goal)) = self.way_up(h, who, to as usize) {
                    self.send(h, who, from.at, goal.at);
                    self.story.acts.moves.start(who, from, goal, 0);
                }
            }
        }
    }

    /// The body turns to somebody who is too far to the side for the head.
    fn turn_to(&mut self, h: &Handle, who: usize, to: usize) {
        // Someone alone has nobody to turn to and stays as they stand.
        if who == to || self.scripted(h, who) {
            return;
        }
        let play = &mut self.story.acts;
        if play.staged || play.moves.moves(who) || !self.story.players.plays(who) {
            return;
        }
        h.run(|r, _| {
            let from = moves::spot(r, who)?;
            let goal = moves::towards(from.at, r.world.things[to].position);
            if moves::turn(from.yaw, goal).abs() > NECK {
                let yaw = moves::turned(from.yaw, goal, REST);
                play.moves.start(who, from, Spot { yaw, ..from }, 0);
            }
            Some(())
        });
    }

    /// Nobody listens over the shoulder for long.
    fn follow_looks(&mut self, h: &Handle, dt: u32) {
        let mut turns = vec![];
        for (&key, e) in &mut self.story.acts.eyes {
            let before = e.ms;
            e.ms = e.ms.saturating_add(dt);
            if let Look::Person(to) = e.look
                && before < PATIENCE
                && e.ms >= PATIENCE
                && self.story.players.speaking != self.story.players.id(key)
            {
                turns.push((key, to as usize));
            }
        }
        for (key, to) in turns {
            let aside = h.run(|r, _| {
                let from = moves::spot(r, key)?;
                let goal = moves::towards(from.at, r.world.things[to].position);
                Some(moves::turn(from.yaw, goal).abs())
            });
            if aside.flatten().is_some_and(|a| a > TURNED_AWAY) {
                self.turn_to(h, key, to);
            }
        }
    }

    /// Plays a part of a clip that the skeleton knows, over the motion of the talk.
    fn play_gesture(&mut self, h: &Handle, who: usize, clip: Clip) {
        let play = &mut self.story.acts;
        if play.moves.moves(who) || !self.story.players.plays(who) {
            return;
        }
        let mut st = h.st();
        let st = &mut *st;
        let (Some(r), Some(clips), Some(mut rng)) =
            (st.running.as_mut(), st.clips.as_mut(), st.rand.clone())
        else {
            return;
        };
        let Some(a) = r.anims[who].as_mut() else {
            return;
        };
        // The scene shows something of its own.
        let own = play.own.get(&who);
        if a.player
            .layer(LayerId::Action)
            .is_some_and(|l| own.is_none_or(|o| o.clip != l.clip.name))
        {
            return;
        }
        let Ok(file) = clips.get(clip.name.as_bytes()) else {
            log::warn!("No clip {} for a gesture", clip.name);
            return;
        };
        let name = file.name.clone();
        a.player
            .start(LayerId::Action, file, 30., ClipOptions::NOLOOP, &mut rng);
        if clip.from > 0 {
            a.player.set_frame(LayerId::Action, f32::from(clip.from));
        }
        let to = f32::from(clip.to);
        play.own.insert(who, Own { clip: name, to });
        let recent = play.recent.entry(who).or_default();
        recent.push(clip.name);
        if recent.len() > 3 {
            recent.remove(0);
        }
    }

    /// Ends the own gestures that are through, and forgets those that the scene replaced.
    fn end_gestures(&mut self, h: &Handle) {
        let play = &mut self.story.acts;
        h.run(|r, _| {
            play.own.retain(|&key, own| {
                let Some(a) = r.anims[key].as_mut() else {
                    return false;
                };
                let Some(l) = a.player.layer(LayerId::Action) else {
                    return false;
                };
                if l.clip.name != own.clip {
                    return false;
                }
                let over = l.finished || l.frame >= own.to - 1.;
                if over {
                    a.player.stop_action();
                }
                !over
            });
        });
    }

    fn stop_gesture(&mut self, h: &Handle, who: usize) {
        let Some(own) = self.story.acts.own.remove(&who) else {
            return;
        };
        h.run(|r, _| {
            if let Some(a) = r.anims[who].as_mut()
                && a.player
                    .layer(LayerId::Action)
                    .is_some_and(|l| l.clip.name == own.clip)
            {
                a.player.stop_action();
            }
        });
    }

    /// After a few steps the one who speaks goes on speaking, and the others listen.
    fn stand_still(&self, h: &Handle, keys: &[usize]) {
        for &key in keys {
            let players = &self.story.players;
            let Some(id) = players.id(key) else { continue };
            if players.speaking == Some(id) {
                ConvWorld::play_motion(h, id, MOTION_TALK, MOTION_SPEED);
            } else {
                listen(h, id);
            }
        }
    }

    /// Nobody stands inside another, and the hero stands where one would talk.
    /// Only the picture changes, the rules keep every place.
    pub(in crate::gate) fn spread_company(&mut self, h: &Handle, talk: &Talk, marked: bool) {
        let team = self.units[..self.team()]
            .iter()
            .filter(|u| u.alive())
            .map(|u| u.key)
            .collect::<Vec<_>>();
        let Some(&hero) = team.first() else { return };
        let partner = talk
            .voices()
            .iter()
            .map(|v| self.voice(talk.cue, v).0)
            .find(|k| !team.contains(k));
        let foe = partner.is_some_and(|k| self.units.iter().any(|u| u.key == k && u.alive()));
        let Some(mut people) = h.run(|r, _| {
            moves::places(r)
                .into_iter()
                .map(|(k, s)| (k, s.at))
                .collect::<HashMap<usize, Pos>>()
        }) else {
            return;
        };
        let mut moved = vec![];
        let Some(&start) = people.get(&hero) else {
            return;
        };
        if !marked
            && !foe
            && let Some(to) = partner.and_then(|k| people.get(&k).copied())
        {
            let far = distance(start, to);
            if (215. ..700.).contains(&far) && self.map.sight(h, start, to) {
                let goal = nav::mix(start, to, 1. - 165. / far);
                if let Some(at) = self.free_spot(h, start, goal, hero, &people) {
                    people.insert(hero, at);
                    moved.push(hero);
                }
            }
        }
        let lead = people[&hero];
        for &key in &team {
            let Some(&at) = people.get(&key) else {
                continue;
            };
            let crowded = people
                .iter()
                .any(|(&k, &p)| k != key && distance(p, at) < ROOM);
            let behind = !marked && !moved.is_empty() && key != hero && distance(at, lead) > 260.;
            if !crowded && !behind {
                continue;
            }
            let goal = if behind {
                nav::mix(lead, at, 150. / distance(at, lead))
            } else {
                at
            };
            if let Some(to) = self.free_spot(h, lead, goal, key, &people)
                && distance(to, at) > 4.
            {
                people.insert(key, to);
                moved.push(key);
            }
        }
        if moved.is_empty() {
            return;
        }
        self.story.acts.spread = true;
        h.run(|r, _| {
            for key in moved {
                world::place(r, key, people[&key]);
            }
        });
    }

    /// The nearest place to `goal` with room for one more, on the floor that leads to `from`.
    fn free_spot(
        &self,
        h: &Handle,
        from: Pos,
        goal: Pos,
        who: usize,
        people: &HashMap<usize, Pos>,
    ) -> Option<Pos> {
        for ring in [0., 45., 75., 105., 140., 180.] {
            let steps = if ring == 0. { 1 } else { 12 };
            for i in 0..steps {
                let a = i as f32 * std::f32::consts::TAU / steps as f32;
                let at = [goal[0] + ring * a.cos(), goal[1] + ring * a.sin(), goal[2]];
                let floor = self.map.pan_floor(from, at);
                let there = (floor[0] - at[0]).hypot(floor[1] - at[1]) < 8.
                    && (floor[2] - from[2]).abs() < 40.;
                let free = people
                    .iter()
                    .all(|(&k, &p)| k == who || distance(p, floor) > ROOM + 6.);
                if there && free && self.map.sight(h, from, floor) {
                    return Some(floor);
                }
            }
        }
        None
    }

    /// A scene begins. Nobody in it is ready to fight, with or without words.
    pub(in crate::gate) fn lower_arms(&mut self, h: &Handle) {
        for i in 0..self.team() {
            let key = self.units[i].key;
            self.join(h, key);
        }
        let hero = self.hero().key;
        let room = self.campaign.journey.room;
        let ready = h.run(|r, _| {
            let me = r.world.things[hero].position;
            (0..r.world.things.len())
                .filter(|&k| {
                    r.world.things[k].thing_type == 0
                        && !r.gone[k]
                        // A body from an earlier fight stays down.
                        && !r.scene.remains.contains_key(&k)
                        && distance(r.world.things[k].position, me) < 1800.
                        && own_pose(room, k).is_none()
                        && fighting(r, k)
                })
                .map(|k| (r.guid(k), k))
                .collect::<Vec<_>>()
        });
        for (id, key) in ready.unwrap_or_default() {
            let dead = self.units.iter().any(|u| u.key == key && !u.alive());
            let guard = h.run(|r, _| on_guard(r, key)) == Some(true);
            let calm = guard || h.has_motion(id, MOTION_LISTEN);
            if dead || self.story.players.id(key).is_some() || !calm {
                continue;
            }
            open_hands(h, key, None);
            listen(h, id);
            stagger(h, key);
            self.story.acts.relaxed.push((id, key));
        }
    }

    /// The scene is over and the picture is dark. Everybody is back in the game.
    pub(in crate::gate) fn raise_arms(&mut self, h: &Handle) {
        self.end_acting(h);
        let play = std::mem::take(&mut self.story.acts);
        h.run(|r, _| {
            heads::forget(r);
            for &(_, key) in &play.relaxed {
                r.hands.remove(&key);
                if let Some(a) = r.anims[key].as_mut() {
                    a.player.fade_pace = 1.;
                }
            }
        });
        for (id, key) in play.relaxed {
            if !self.units.iter().any(|u| u.key == key && !u.alive()) {
                world::stand(h, id);
            }
        }
    }

    /// Ends the walks and gestures of a talk and sends everybody home.
    pub(super) fn settle_scene(&mut self, h: &Handle) {
        let keys = self.story.acts.own.keys().copied().collect::<Vec<_>>();
        for key in keys {
            self.stop_gesture(h, key);
        }
        let team = self.units[..self.team()]
            .iter()
            .map(|u| (u.key, u.at))
            .collect::<Vec<_>>();
        let play = &mut self.story.acts;
        play.deeds.clear();
        play.next = 0;
        play.walked.clear();
        play.since_walk = None;
        play.begun = false;
        play.recent.clear();
        play.eyes.clear();
        let spread = std::mem::take(&mut play.spread);
        let homes = std::mem::take(&mut play.homes);
        h.run(|r, _| {
            play.moves.settle(r);
            go_home(r, homes);
            if spread {
                for (key, at) in team {
                    world::place(r, key, at);
                }
            }
        });
    }
}

/// Whether somebody is on guard who has a calmer way to stand.
pub(super) fn on_guard(r: &Running, key: usize) -> bool {
    let Some(a) = r.anims[key].as_ref() else {
        return false;
    };
    let base = a.player.layer(LayerId::Base);
    if base.is_some_and(|l| calmer(&l.clip.name).is_some()) {
        return true;
    }
    let listens =
        (a.set.as_ref()).is_some_and(|set| !set.run(MOTION_LISTEN as u16, false).is_empty());
    listens && fighting(r, key) && !listening(r, key)
}

/// Whether somebody stands like in a fight although there is a calmer way.
fn fighting(r: &Running, key: usize) -> bool {
    use vtm_game::anim::motion::STAND;
    rests_in(r, key, STAND..STAND + 16)
}

/// Some people listen in the same way as they stand.
fn listening(r: &Running, key: usize) -> bool {
    rests_in(r, key, MOTION_LISTEN as u16..MOTION_LISTEN as u16 + 1)
}

fn rests_in(r: &Running, key: usize, mut motions: std::ops::Range<u16>) -> bool {
    let Some(a) = r.anims[key].as_ref() else {
        return false;
    };
    let (Some(set), Some(base)) = (&a.set, a.player.layer(LayerId::Base)) else {
        return false;
    };
    motions.any(|motion| {
        set.run(motion, false)
            .iter()
            .any(|e| e.clip_name().eq_ignore_ascii_case(&base.clip.name))
    })
}

/// People of one kind do not breathe in step.
pub(super) fn stagger(h: &Handle, key: usize) {
    h.run(|r, _| {
        let Some(a) = r.anims[key].as_mut() else {
            return;
        };
        a.player.fade_pace = CALM;
        let long = a
            .player
            .layer(LayerId::Base)
            .map_or(0., |l| l.clip.duration());
        if long > 2. {
            let part = (key as f32 * 0.381_966).fract();
            a.player
                .set_frame(LayerId::Base, (part * (long - 1.)).floor());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_walks_up_only_when_it_brings_them_nearer() {
        let here = [0.; 3];
        assert_eq!(up_to(here, [120., 0., 0.]), None);
        let near = up_to(here, [170., 0., 0.]).unwrap();
        assert!((170. - near[0] - 112.).abs() < 0.1);
        let far = up_to(here, [400., 0., 0.]).unwrap();
        assert!((far[0] - 95.).abs() < 0.1);
        // Not through half a town.
        assert_eq!(up_to(here, [1400., 0., 0.]), None);
    }

    /// Someone alone is told to look at themselves. That is no direction.
    #[test]
    #[ignore = "Rooms of the separate VTM_DATA copy"]
    fn nobody_turns_to_themselves() {
        let start = crate::gate::turns::before(Cue::FirstMember).unwrap();
        let (mut g, h) = crate::gate::performance_check::rehearsal(start);
        g.start_talk(&h, Cue::FirstMember);
        g.scene_tick(&h, 33, None);
        let free: Vec<usize> = (g.story.players.keys().into_iter())
            .filter(|&k| !g.scripted(&h, k) && !g.story.acts.moves.moves(k))
            .collect();
        let &[who, other, ..] = &free[..] else {
            panic!("{free:?} can turn");
        };
        assert!(!g.story.acts.staged);
        // The back to somebody, and away from the direction that no way at all would give.
        for (to, turns) in [(who, false), (other, true)] {
            h.run(|r, _| {
                let here = r.world.things[who].position;
                let goal = moves::towards(here, r.world.things[to].position);
                let away = (goal + 180.).to_radians();
                let (sin, cos) = away.sin_cos();
                r.world.things[who].rotation = [[cos, sin, 0.], [-sin, cos, 0.], [0., 0., 1.]];
                assert!(moves::turn(moves::spot(r, who).unwrap().yaw, goal).abs() > 179.);
            });
            g.turn_to(&h, who, to);
            assert_eq!(g.story.acts.moves.moves(who), turns);
        }
    }

    #[test]
    fn every_line_has_its_own_seed() {
        assert_ne!(seed("Yes.", 1), seed("Yes.", 2));
        assert_ne!(seed("Yes.", 1), seed("No.", 1));
    }
}
