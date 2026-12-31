//! Films the conversations. Each line gives its cast and its words to the
//! camera of the engine, which chooses the takes. This file also keeps what
//! belongs to a film and not to a room: the dips to black and the way back
//! from an original camera track to the people.
use super::shots::{self, Shot, Who};
use super::*;
use crate::gate::ui::settings::Filming;
use crate::scene3d::filmed::SeenRoom;
use vtm_game::camera::{
    Cinema, Source, SpeakerPose,
    director::{self, Beat, Kind},
};
use vtm_game::rpg::conversation::reading::Reading;

/// How long a scene takes to appear from black, and the world after it.
const OPEN: f32 = 520.;
/// Takes shorter than this look like a mistake.
const SHORT: u32 = 2300;
/// How long an original track may rest on its last picture, and how long one
/// that does not move at all.
const REST: u32 = 850;
const STILL: u32 = 3200;
/// Without words a view is over this long after its last move. Then the film goes on for so long.
const PAUSE: f32 = 500.;
/// Whoever has gone so far from where a view expected them is no longer in it.
const LEFT: f32 = 190.;
/// Someone may cross the picture. Whoever stands in it for so long ends the view, but not every moment.
const CROSSING: u32 = 420;
const AGAIN: u32 = 1800;
/// What the view that takes the place of a spoiled one needs at least.
const GLIMPSE: u32 = 1200;
const QUIET: u32 = 12_500;
/// What a script still shows after the last word. Its page stands in the book under the scene.
const AFTERWARDS: &str = "(afterwards)";

/// Who is in the picture of a line.
#[derive(Clone)]
pub(super) struct Cast {
    pub guid: i32,
    actor: usize,
    listener: usize,
    crowd: Vec<ThingId>,
    pose: SpeakerPose,
    pair: bool,
    /// The original close dialogue view belongs to the scenes after Prague.
    near: bool,
}

/// What the script says about the running line.
#[derive(Default)]
pub(super) struct Words {
    pub reading: Option<Reading>,
    /// Who speaks after it.
    pub next: Option<usize>,
    last: bool,
    /// How much of the talk is over, 0 to 1.
    progress: f32,
    /// When a line names someone who is here, and who that is.
    pub mentions: Vec<(u32, ThingId)>,
    /// The takes that were written for this line, and who else is in them.
    orders: Vec<(f32, Shot, Option<ThingId>)>,
}

/// Something that is done without a word. Its page stands in the book under the scene.
#[derive(Clone)]
pub(super) struct Deed {
    pub cue: Cue,
    pub name: String,
    /// Who does it, and to whom.
    pub pair: (usize, usize),
    pub ms: u32,
}

#[derive(Default)]
pub(in crate::gate) struct Lens {
    /// How much black lies over the picture, 0 to 1.
    dark: f32,
    /// A scene was on the screen in the last frame.
    running: bool,
    /// It ended with a journey.
    leaves: bool,
    /// The last picture of a film is still on the screen, and the scene goes on behind it.
    pub(super) held: bool,
    /// The lamp of the prison hangs at the lever.
    pub(super) lever: bool,
    /// The people of a line that an original track shows from afar.
    waiting: Option<Cast>,
    rest: u32,
    /// The length of the line that is spoken and how much of it is over.
    line: (u32, u32),
    /// The two who were filmed last.
    pair: Option<(usize, usize)>,
    /// The people of the line that is filmed, how long nobody has seen its face, and how long it has been filmed.
    filmed: Option<Cast>,
    lost: u32,
    since: u32,
    /// The running views were written for a deed. Nothing else is looked at before they are over.
    written: bool,
    /// Where the picture comes from, and how long it has.
    source: Source,
    shown: u32,
    /// It is filmed as soon as the scene is on the screen.
    pub(super) deed: Option<Deed>,
    pub(super) key: facelight::Key,
    pub(super) words: Words,
}

/// The two of a line who can be filmed. Nobody films an empty wall.
fn in_sight(
    actor: usize,
    listener: usize,
    hero: usize,
    seen: impl Fn(usize) -> bool,
) -> (usize, usize) {
    match (seen(actor), seen(listener)) {
        (true, true) => (actor, listener),
        (true, false) => (actor, actor),
        (false, true) => (listener, listener),
        (false, false) => (hero, hero),
    }
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Lens {
    /// The black over the picture as a colour. None while there is none.
    pub(in crate::gate) fn veil(&self) -> Option<u32> {
        let alpha = (smooth(self.dark) * 255.) as u32;
        (alpha > 0).then_some(alpha << 24)
    }
    /// How much of the running line will be over in so many milliseconds, 0 to 1.
    /// None where nobody films.
    pub(in crate::gate) fn spoken(&self, ahead: u32) -> Option<f32> {
        let (long, now) = self.line;
        (long > 0).then(|| ((now + ahead) as f32 / long as f32).min(1.))
    }
    pub(super) fn speak(&mut self, ms: u32) {
        self.line = (ms, 0);
        self.filmed = None;
    }
    /// A track of the script came into the running line. The film goes on when it has come to rest.
    pub(super) fn interrupted(&mut self) {
        self.rest = 0;
        if self.waiting.is_none() {
            self.waiting = self.filmed.take();
        }
    }
    /// Who spoke last.
    pub(super) fn speaker(&self) -> Option<ThingId> {
        self.pair.map(|(actor, _)| ThingId(actor as u32))
    }
    /// A scene is on the screen.
    pub(in crate::gate) fn open(&self) -> bool {
        self.running
    }
}

impl Gate {
    /// Whether a scene is on the screen. The silence after a fight still shows its field, as it was left.
    pub(in crate::gate) fn filmed(&self) -> bool {
        self.cinematic() && !self.field_in_view()
    }

    /// Whether spoken lines stand under the picture and not in a window.
    pub(in crate::gate) fn subtitled(&self) -> bool {
        self.settings.taste.filming() != Filming::Original
    }

    /// The scene has ended with a journey. The picture stays black until the next place is there, for it stands on
    /// the screen as long as that is read.
    pub(in crate::gate) fn departs(&self) -> bool {
        self.story.lens.leaves && self.reload.is_some()
    }

    /// The scene is over, and with it the last picture that a film [left](vtm_game::camera::Camera::part).
    pub(in crate::gate) fn view_returns(&self, h: &Handle) {
        if h.run(|r, _| r.camera.holds()) == Some(true) {
            h.camera(|cam, world| cam.let_go(world));
        }
    }

    /// The log says where each picture of a scene comes from.
    fn note_source(&mut self, h: &Handle, dt: u32) {
        let source = h.run(|r, _| r.camera.source()).unwrap_or_default();
        let lens = &mut self.story.lens;
        if lens.source != source {
            let (before, ms) = (lens.source, lens.shown);
            log::debug!(
                "The picture: {source:?} after {before:?} for {ms} ms, {:.2} dark",
                lens.dark
            );
            (lens.source, lens.shown) = (source, 0);
        }
        lens.shown = lens.shown.saturating_add(dt);
    }

    /// Before every step of a scene, and once after it.
    pub(in crate::gate) fn roll_camera(&mut self, h: &Handle, dt: u32) {
        let running = self.filmed();
        let filming = self.settings.taste.filming();
        // Its own fades open these.
        let faded = self.story.in_shot()
            || self.story.film.is_some()
            || !self.story.credits.is_empty()
            || self.story.road.is_some()
            || self.story.view != 0;
        let trade = self.story.shop.is_some();
        let lens = &mut self.story.lens;
        let began = running && !lens.running;
        let ended = !running && lens.running;
        lens.running = running;
        if began || ended {
            lens.leaves = ended && self.reload.is_some();
        }
        if filming == Filming::Original {
            lens.dark = 0.;
        } else if !(began || ended) {
            lens.dark = (lens.dark - dt as f32 / OPEN).max(0.);
        } else if !faded && !trade {
            lens.dark = 1.;
        }
        if began || ended {
            h.run(|r, _| r.calm = running);
        }
        if running || ended {
            self.note_source(h, dt);
        }
        let lens = &mut self.story.lens;
        if !running {
            lens.waiting = None;
            lens.filmed = None;
            lens.line = (0, 0);
            lens.pair = None;
            lens.deed = None;
            lens.words = Words::default();
            lens.key = Default::default();
            if ended {
                self.story.bounce = None;
                self.raise_arms(h);
            }
            self.view_returns(h);
            return;
        }
        lens.line.1 = lens.line.1.saturating_add(dt);
        if began {
            self.lower_arms(h);
        }
        self.play_parts(h, dt);
        let motion = if self.settings.taste.less_motion {
            0.
        } else {
            1.
        };
        let cinema = (filming != Filming::Original).then_some(Cinema { motion });
        h.camera_do(|cam| cam.set_cinema(cinema));
        if let Some(deed) = self.story.lens.deed.take() {
            self.film_deed(h, &deed);
        }
        self.leave_track(h, dt);
        self.watch_picture(h, dt);
        self.film_silence(h);
    }

    /// People walk while someone speaks. When one of them stops in front of the lens, or the one in the picture has
    /// left it, the line goes on from another side.
    fn watch_picture(&mut self, h: &Handle, dt: u32) {
        let lens = &mut self.story.lens;
        lens.since = lens.since.saturating_add(dt);
        let Some(cast) = &lens.filmed else { return };
        let Some(talk) = self.story.talk.as_ref().filter(|t| !t.silent()) else {
            lens.lost = 0;
            return;
        };
        let left = talk.timer;
        let Some((_, age)) = h.camera_do(|cam| cam.take()).flatten() else {
            lens.lost = 0;
            return;
        };
        let crowd = Self::seen_people(h);
        let (good, next) = h
            .camera(|cam, world| (cam.shows_subject(world, &crowd), cam.coming(world, &crowd)))
            .unwrap_or((true, None));
        lens.lost = if good { 0 } else { lens.lost + dt };
        let lost = lens.lost >= CROSSING && age >= 900. && lens.since >= AGAIN && left >= SHORT;
        // The views of a line are planned when it begins. Someone who has stepped into one of them since then is
        // noticed just before the cut, and the line goes on from a side where nobody stands.
        let spoiled =
            left >= GLIMPSE && next.is_some_and(|(ms, clear)| !clear && ms <= 2. * dt as f32);
        if !lost && !spoiled {
            return;
        }
        let mut cast = cast.clone();
        cast.crowd = crowd;
        let what = if spoiled { "next view" } else { "view" };
        log::debug!("The {what} is lost after {age:.0} ms, {left} ms are left");
        self.film_cut(h, &cast, left, Beat::Line, true);
    }

    /// Nobody speaks and the last view is over. Whoever does something is followed, and otherwise the camera
    /// looks at the people of the talk. It never stays on a place that someone has left.
    fn film_silence(&mut self, h: &Handle) {
        let story = &self.story;
        if !self.subtitled()
            || story.in_shot()
            || story.film.is_some()
            || story.shop.is_some()
            || story.view != 0
            || story.talk.as_ref().is_some_and(|t| !t.silent())
        {
            return;
        }
        let Some((take, age)) = h.camera_do(|cam| cam.take()).flatten() else {
            return;
        };
        let on = take.subject.0 as usize;
        let crowd = Self::seen_people(h);
        let there = |k: usize| crowd.contains(&ThingId(k as u32));
        let left = !there(on)
            || take.kind != Kind::Along
                && h.run(|r, _| {
                    let at = r.world.things[on].position;
                    (at[0] - take.anchor[0]).hypot(at[1] - take.anchor[1]) > LEFT
                }) == Some(true);
        // Whoever has just been given something to do is seen doing it, not only after the last view is over.
        let doer = self.doer(h, &crowd);
        let face = |k| matches!(k, Kind::Close | Kind::Face | Kind::Eyes);
        let rest = match doer {
            Some(k) if k == on && !face(take.kind) => 1700.,
            Some(_) => 900.,
            None if left => 1200.,
            None => take.span() + PAUSE,
        };
        if age < rest {
            return;
        }
        self.story.originals.acts.clear();
        if let Some(actor) = doer {
            self.film_doer(h, actor, crowd);
            return;
        }
        let hero = self.hero().key;
        let walks = h
            .run(|r, _| {
                let own = &self.story.originals;
                let at = r.world.things[hero].position;
                crowd
                    .iter()
                    .map(|c| c.0 as usize)
                    .filter(|&k| own.strides(r.guid(k)))
                    .map(|k| (k, distance(r.world.things[k].position, at)))
                    .filter(|w| w.1 < 1100.)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|w| w.0)
            })
            .flatten();
        let (a, b) = self.story.lens.pair.unwrap_or((hero, hero));
        // The one who was seen last makes room for the other.
        let (a, b) = if a == on { (b, a) } else { (a, b) };
        let actor = walks.or([a, b, hero].into_iter().find(|&k| there(k)));
        let Some(actor) = actor else { return };
        let near = |&k: &usize| {
            k != actor
                && there(k)
                && h.run(|r, _| {
                    let at = |k: usize| r.world.things[k].position;
                    distance(at(k), at(actor)) < 500.
                }) == Some(true)
        };
        let listener = [a, b, hero].into_iter().find(near);
        let cast = Cast {
            guid: 0,
            actor,
            listener: listener.unwrap_or(actor),
            crowd,
            pose: if walks.is_some() {
                SpeakerPose::Moving
            } else {
                self.bearing(actor)
            },
            pair: listener.is_some() && walks.is_none(),
            near: true,
        };
        log::debug!("Silence: {actor} and {listener:?}, walks {walks:?}, before {on}");
        self.story.lens.words = Words {
            progress: 0.5,
            ..Words::default()
        };
        self.film(h, &cast, QUIET, Beat::Silence);
    }

    /// Whom the script has made do something in a node without words. The two of the talk come before anybody else.
    fn doer(&self, h: &Handle, crowd: &[ThingId]) -> Option<usize> {
        let own = &self.story.originals;
        if self.story.talk.is_none() || self.story.lens.written || own.acts.is_empty() {
            return None;
        }
        let two = self.story.lens.pair;
        let apart = |k: usize| two.is_none_or(|(a, b)| k != a && k != b);
        h.run(|r, _| {
            (crowd.iter().map(|c| c.0 as usize))
                .filter(|&k| {
                    let id = r.guid(k);
                    own.acts.contains(&id) && !own.strides(id)
                })
                .min_by_key(|&k| apart(k))
        })
        .flatten()
    }

    /// Films someone who does something without a word, together with whoever has a part in it.
    fn film_doer(&mut self, h: &Handle, actor: usize, crowd: Vec<ThingId>) {
        let hero = self.hero().key;
        let (a, b) = self.story.lens.pair.unwrap_or((hero, hero));
        let listener = h
            .run(|r, _| {
                let own = &self.story.originals;
                let at = |k: usize| r.world.things[k].position;
                let near = |&k: &usize| {
                    k != actor
                        && crowd.contains(&ThingId(k as u32))
                        && distance(at(k), at(actor)) < 500.
                };
                let helps = |&k: &usize| own.poses(r.guid(k));
                let all = || crowd.iter().map(|c| c.0 as usize).filter(near);
                (all().filter(helps))
                    .min_by(|&m, &n| {
                        distance(at(m), at(actor)).total_cmp(&distance(at(n), at(actor)))
                    })
                    .or([a, b, hero].into_iter().find(near))
            })
            .flatten();
        log::debug!("Silence: {actor} does something, {listener:?} is there");
        let cast = Cast {
            guid: 0,
            actor,
            listener: listener.unwrap_or(actor),
            crowd,
            pose: self.bearing(actor),
            pair: listener.is_some(),
            near: true,
        };
        self.story.lens.words = Words {
            progress: 0.5,
            ..Words::default()
        };
        let left = self.story.talk.as_ref().map_or(0, |t| t.timer);
        self.film(h, &cast, left.max(1700), Beat::Deed);
    }

    /// Films a node without words by the page the book has for it.
    pub(super) fn film_node(&mut self, talk: &Talk) {
        let Some((event, node)) = talk.delivered_node().filter(|_| talk.delay) else {
            return;
        };
        let name = format!("({event}.{node})");
        if shots::of(talk.cue, &name, &Reading::of("")).is_empty() {
            return;
        }
        let hero = self.hero().key;
        self.story.lens.deed = Some(Deed {
            cue: talk.cue,
            name,
            pair: self.story.lens.pair.unwrap_or((hero, hero)),
            ms: talk.timer,
        });
    }

    /// Films what follows on the last word, if the book has a page for it.
    pub(super) fn film_ending(&mut self, cue: Cue, ms: u32) {
        if shots::of(cue, AFTERWARDS, &Reading::of("")).is_empty() {
            return;
        }
        let hero = self.hero().key;
        self.story.lens.deed = Some(Deed {
            cue,
            name: AFTERWARDS.to_owned(),
            pair: self.story.lens.pair.unwrap_or((hero, hero)),
            ms,
        });
    }

    /// Films what two people do without a word, by the page the book has for it.
    pub(in crate::gate) fn film_page(
        &mut self,
        h: &Handle,
        (cue, name): (Cue, &'static str),
        pair: (usize, usize),
        ms: u32,
    ) {
        if self.subtitled() {
            self.story.lens.deed = Some(Deed {
                cue,
                name: name.to_owned(),
                pair,
                ms,
            });
        } else {
            self.frame_speaker(h, pair.0, pair.1);
        }
    }

    /// Whether the shot book has a page for something that is done without a word.
    #[cfg(test)]
    pub(in crate::gate) fn has_page(cue: Cue, deed: &str) -> bool {
        !shots::of(cue, deed, &Reading::of("")).is_empty()
    }

    fn film_deed(&mut self, h: &Handle, deed: &Deed) {
        if !self.subtitled() {
            return;
        }
        let Some(cast) = self.cast(h, deed.pair.0, deed.pair.1) else {
            return;
        };
        self.story.lens.words = Words {
            progress: 0.5,
            orders: self.orders(deed.cue, &deed.name, &Reading::of("")),
            ..Words::default()
        };
        self.film(h, &cast, deed.ms, Beat::Silence);
        self.story.lens.written = true;
    }

    /// Everyone who can be seen. Bats, rats and spiders have the same type as people.
    fn seen_people(h: &Handle) -> Vec<ThingId> {
        h.run(|r, _| {
            (r.world.things.iter().enumerate())
                .filter(|(k, t)| matches!(t.thing_type, 0 | 7) && !r.gone[*k])
                // A shot of someone who hides would show an empty wall.
                .filter(|(k, _)| r.scene.looks.get(*k).is_none_or(|l| l.alpha > 0.2))
                .filter(|(k, _)| {
                    let a = r.anims.get(*k).and_then(|a| a.as_ref());
                    a.is_none_or(|a| a.model.bounds[5] - a.model.bounds[2] >= 90.)
                })
                .map(|(i, _)| ThingId(i as u32))
                .collect()
        })
        .unwrap_or_default()
    }

    /// How long the take has been on the screen, and the rooms of the people in it with the place of each
    /// head. No opening has to lead there from the room of the lens.
    pub(crate) fn filmed_rooms(&self, h: &Handle) -> Option<(f32, Vec<SeenRoom>)> {
        if !self.cinematic() {
            return None;
        }
        let (_, age) = h.camera_do(|cam| cam.on_screen()).flatten()?;
        let crowd = Self::seen_people(h);
        let heads = h.camera(|cam, world| cam.in_picture(world, &crowd))?;
        h.run(|r, _| {
            let room = |id: ThingId| r.world.things[id.0 as usize].sector;
            let rooms = heads
                .iter()
                .filter_map(|&(id, head)| Some((room(id)?, head)));
            (age, rooms.collect())
        })
    }

    /// Who sits or lies instead of standing.
    fn bearing(&self, actor: usize) -> SpeakerPose {
        let arm = self.campaign.journey.story.tunnels.arm;
        match self.campaign.journey.room {
            Place(23) if actor == if arm { 29 } else { 30 } => SpeakerPose::Seated,
            Place(45) if actor == 116 => SpeakerPose::Reclining,
            _ => SpeakerPose::Standing,
        }
    }

    /// An original track shows the place. When it has come to rest, the film
    /// goes on with the people, as long as the line is long enough for a take.
    fn leave_track(&mut self, h: &Handle, dt: u32) {
        let lens = &mut self.story.lens;
        if lens.waiting.is_none() {
            return;
        }
        let Some(talk) = &self.story.talk else {
            lens.waiting = None;
            return;
        };
        if talk.waiting || talk.delay {
            return;
        }
        let left = talk.timer;
        let rested = h
            .camera_do(|cam| cam.path().map(|p| (p.is_past_end(), p.end_time() < 500.)))
            .flatten();
        let still = match rested {
            Some((false, _)) => {
                lens.rest = 0;
                return;
            }
            Some((true, still)) => still,
            None => false,
        };
        lens.rest = lens.rest.saturating_add(dt);
        if lens.rest < if still { STILL } else { REST } || left < SHORT {
            return;
        }
        // The film clears it. Until then it says that a track came first.
        if let Some(cast) = lens.waiting.clone() {
            log::debug!("The film goes on after the track, {left} ms are left");
            self.story.track = None;
            self.film(h, &cast, left, Beat::Line);
        }
    }

    /// Reads the line for the camera before it is heard.
    pub(super) fn read_line(&mut self, h: &Handle, talk: &Talk) {
        let ahead = talk.ahead();
        // An answer of the hero comes next, or a voice of the script.
        let next = if ahead.answers {
            Some("Christof")
        } else {
            ahead.speaker.as_deref()
        };
        let next = next.map(|name| self.line_of(talk, name, 1).0);
        let next = next.filter(|&k| h.run(|r, _| !r.gone[k]).unwrap_or(false));
        let said = talk.line as f32;
        let reading = Reading::of(&talk.text);
        let orders = self.orders(talk.cue, &talk.text, &reading);
        self.story.lens.words = Words {
            reading: Some(reading),
            next,
            last: ahead.left == 0 && !ahead.open,
            progress: said / (said + ahead.left as f32).max(1.),
            mentions: Vec::new(),
            orders,
        };
    }

    /// The takes of the book for a line or a deed, and who else is in them.
    fn orders(&self, cue: Cue, text: &str, reading: &Reading) -> Vec<(f32, Shot, Option<ThingId>)> {
        let third = |shot: &Shot| match shot.who {
            Who::Named(name) => Some(ThingId(self.voice(cue, name).0 as u32)),
            Who::Key(key) => Some(ThingId(key as u32)),
            Who::Speaker | Who::Listener => None,
        };
        (shots::of(cue, text, reading).into_iter())
            .map(|(at, shot)| (at, shot, third(&shot)))
            .collect()
    }

    /// An original track belongs to this line. The people wait for their turn.
    pub(super) fn follow_track(&mut self, h: &Handle, cast: Option<Cast>) {
        let star = cast.as_ref().map(|c| ThingId(c.actor as u32));
        h.camera_do(|cam| cam.set_star(star));
        let lens = &mut self.story.lens;
        lens.rest = 0;
        lens.waiting = cast;
    }

    /// Turns the two to each other and says who is in the picture.
    pub(super) fn cast(&mut self, h: &Handle, actor: usize, listener: usize) -> Option<Cast> {
        let voice = h.run(|r, _| r.guid(actor))?;
        // A voice without a body is heard, and the picture stays with the one
        // who listens to it.
        let hero = self.hero().key;
        let (actor, listener) = h.run(|r, _| {
            let seen = |i: usize| {
                !r.gone[i]
                    && r.world.things[i].model.is_some()
                    && r.scene.looks.get(i).is_none_or(|l| l.alpha > 0.2)
            };
            in_sight(actor, listener, hero, seen)
        })?;
        let (guid, other, a, b) = h.run(|r, _| {
            (
                r.guid(actor),
                r.guid(listener),
                r.world.things[actor].position,
                r.world.things[listener].position,
            )
        })?;
        let crowd = Self::seen_people(h);
        self.story.lens.pair = Some((actor, listener));
        let room = self.campaign.journey.room;
        // The Count sits with his cup. What the original's script has him do with it goes first.
        if room == Place(54)
            && let Some(id) = h.run(|r, _| r.guid(40))
            && !self.story.originals.poses(id)
        {
            let pose = if actor == 40 { "special2" } else { "special1" };
            Self::cast_motion(h, id, pose, true);
        }
        // The original's script gives Luther his gestures. He only lies there until it does.
        if room == Place(45) && actor == 116 && !self.story.originals.poses(guid) {
            let glass = self.campaign.journey.story.tower.glass;
            let pose = if glass { "special4" } else { "special3" };
            Self::cast_motion(h, guid, pose, false);
        }

        let near = matches!(room, Place(_));
        // The script lets the speaker walk while they talk: they look ahead and the camera goes along.
        let strides = self.story.originals.strides(voice);
        let pair = !strides && actor != listener && other != 0 && (near || distance(a, b) < 380.);
        if pair {
            self.face_pair(h, actor, listener);
        }
        let pose = match self.bearing(actor) {
            SpeakerPose::Standing if strides => SpeakerPose::Moving,
            pose => pose,
        };
        Some(Cast {
            guid: voice,
            actor,
            listener,
            crowd,
            pose,
            pair,
            near,
        })
    }

    /// Films the cast for `ms`. With the original camera it sets the view of before.
    pub(super) fn film(&mut self, h: &Handle, cast: &Cast, ms: u32, beat: Beat) {
        self.film_cut(h, cast, ms, beat, false);
    }

    /// The same. `cut` ends the running view at once.
    fn film_cut(&mut self, h: &Handle, cast: &Cast, ms: u32, beat: Beat, cut: bool) {
        let one = ThingId(cast.actor as u32);
        // Someone far away is not part of this talk.
        let other = if cast.pair {
            ThingId(cast.listener as u32)
        } else {
            one
        };
        let foot = self.foot(beat);
        // The wish belongs to the first words. After a track of the original it has been fulfilled.
        let tracked = self.story.lens.waiting.is_some();
        let wish = (beat == Beat::Line && !tracked && !cut)
            .then(|| self.wish(h))
            .flatten();
        let wish = wish.filter(|w| cast.crowd.contains(&w.who));
        if let Some(w) = &wish {
            let who = match w.who {
                id if id == one => "speaker",
                id if id == other => "listener",
                _ => "third",
            };
            log::debug!(
                "Wish {who} {} {} of {}",
                w.kind.map_or("any", Kind::name),
                w.angle.map_or("any", director::Angle::name),
                w.who.0
            );
        }
        let lens = &mut self.story.lens;
        lens.waiting = None;
        lens.filmed = (beat == Beat::Line).then(|| cast.clone());
        lens.written = false;
        (lens.lost, lens.since) = (0, 0);
        // What was heard before this moment is over.
        let begun = match beat {
            Beat::Line => (lens.line.0 + 320).saturating_sub(ms),
            Beat::Choice | Beat::Silence | Beat::Deed => 0,
        };
        let empty = Reading::of("");
        let words = &lens.words;
        let mentions = words
            .mentions
            .iter()
            .filter(|m| m.0 >= begun)
            .map(|&(at, who)| (at - begun, who))
            .collect::<Vec<_>>();
        // A view that somebody spoils is not asked for again.
        let mut orders = Vec::new();
        let planned = beat != Beat::Choice && !cut;
        for (at, shot, third) in words.orders.iter().filter(|_| planned) {
            let who = match shot.who {
                Who::Speaker => None,
                // Someone far off is not in the same picture, yet a shot of their own shows them.
                Who::Listener => Some(ThingId(cast.listener as u32)),
                Who::Named(_) | Who::Key(_) => *third,
            };
            if who.is_some_and(|id| !cast.crowd.contains(&id)) {
                continue;
            }
            let at = (at * (begun + ms) as f32) as u32;
            let order = director::Order {
                at: at.saturating_sub(begun),
                who,
                kind: Some(shot.kind),
                angle: shot.angle,
                act: shot.act,
                power: shot.power,
                flow: shot.flow,
            };
            // Of those that should have begun already only the last one is left.
            if orders.last().is_some_and(|o: &director::Order| o.at == 0) && order.at == 0 {
                orders.pop();
            }
            orders.push(order);
        }
        let from = std::time::Instant::now();
        let filmed = h
            .camera(|cam, v| {
                let line = director::Line {
                    actor: one,
                    listener: (other != one).then_some(other),
                    crowd: &cast.crowd,
                    pose: cast.pose,
                    ms,
                    begun,
                    cut,
                    beat,
                    layout: cam.layout(foot),
                    reading: words.reading.as_ref().unwrap_or(&empty),
                    next: words.next.map(|k| ThingId(k as u32)),
                    last: words.last,
                    progress: words.progress,
                    mentions: &mentions,
                    wish,
                    orders: &orders,
                };
                let takes = cam.film_line(v, &line);
                (!takes.is_empty() || cam.take().is_some()).then_some(takes)
            })
            .flatten();
        if let Some(takes) = filmed {
            let spent = from.elapsed().as_secs_f32() * 1000.;
            log::debug!("Planned {} takes in {spent:.1} ms", takes.len());
            for t in &takes {
                log::debug!(
                    "Take {} {} {} of {} at {} ms, head {:.0?}, eye {:.0?}, lens {:.0}",
                    t.kind.name(),
                    t.angle.name(),
                    t.act.name(),
                    t.subject.0,
                    t.start,
                    t.anchor,
                    t.frame(0., 1.).eye,
                    t.keys[0].lens
                );
            }
            return;
        }
        // The original keeps the last view while an answer is chosen.
        if beat != Beat::Line {
            return;
        }
        h.camera(|cam, v| {
            let listener = ThingId(cast.listener as u32);
            if cast.near {
                cam.frame_dialogue(v, one, listener, &cast.crowd, cast.pose);
            } else if cast.pair {
                cam.setup_cutscene(v, one, Some(listener));
                cam.set_shot(v, 6, 2, 1, false, 0.);
            } else {
                cam.setup_one_shot(v, one);
            }
        });
    }

    /// Christof answers for the company.
    pub(super) fn chooser(&self) -> usize {
        self.units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
            .map_or(self.hero().key, |u| u.key)
    }

    /// The one who chooses an answer, with the other in front of the lens.
    pub(super) fn film_choice(&mut self, h: &Handle, actor: usize, listener: usize) {
        let hero = self.chooser();
        let other = if actor == hero { listener } else { actor };
        if let Some(cast) = self.cast(h, hero, other) {
            self.film(h, &cast, 60_000, Beat::Choice);
        }
    }

    /// The height of the picture in units of the interface.
    fn picture_high(&self) -> f32 {
        self.target_size().1 as f32 / self.ui.unit.scale.max(0.1)
    }
    /// How much of the picture `n` answers hide, about.
    fn answers_cover(&self, n: usize) -> f32 {
        let high = self.picture_high();
        ((240. + 46. * n as f32) / high.max(1.)).clamp(0.2, 0.55)
    }

    /// The part of the picture under the words.
    fn foot(&self, beat: Beat) -> f32 {
        if !self.subtitled() {
            return 0.;
        }
        match beat {
            Beat::Silence | Beat::Deed => 0.,
            Beat::Line => crate::gate::ui::windows::parts::talk::covers(self.picture_high()),
            Beat::Choice => {
                self.answers_cover(self.story.talk.as_ref().map_or(3, |t| t.choices.len()))
            }
        }
    }

    pub(in crate::gate) fn frame_speaker(
        &mut self,
        h: &Handle,
        actor: usize,
        listener: usize,
    ) -> Option<i32> {
        let cast = self.cast(h, actor, listener)?;
        self.film(h, &cast, 4000, Beat::Line);
        Some(cast.guid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::ui::check::stage::{Fill, scene};
    use vtm_game::camera::CameraWorld;

    #[test]
    fn nobody_films_someone_who_is_not_there() {
        let film = |gone: &[usize]| in_sight(5, 6, 1, |i| !gone.contains(&i));
        assert_eq!(film(&[]), (5, 6));
        assert_eq!(film(&[6]), (5, 5));
        assert_eq!(film(&[5]), (6, 6));
        assert_eq!(film(&[5, 6]), (1, 1));
    }

    #[test]
    fn a_scene_opens_from_black_and_gives_the_world_back_the_same_way() {
        let (mut g, h) = scene(Fill::Plain);
        g.settings.taste.scenes = 0;
        assert_eq!(g.story.lens.veil(), None);
        g.story.castle_ms = 1;
        g.roll_camera(&h, 16);
        assert_eq!(g.story.lens.veil(), Some(0xff00_0000));
        for _ in 0..40 {
            g.roll_camera(&h, 16);
        }
        assert_eq!(g.story.lens.veil(), None);
        g.story.castle_ms = 0;
        g.roll_camera(&h, 16);
        assert_eq!(g.story.lens.veil(), Some(0xff00_0000));
        for _ in 0..40 {
            g.roll_camera(&h, 16);
        }
        assert_eq!(g.story.lens.veil(), None);
    }

    #[test]
    #[ignore = "A scene in the separate VTM_DATA copy"]
    fn the_last_picture_stays_until_the_scene_is_over() {
        let (mut g, h) = crate::gate::performance_check::rehearsal(Default::default());
        let source = || h.run(|r, _| r.camera.source()).unwrap();
        // With the original camera nothing stays.
        for (scenes, between) in [(0, Source::Held), (1, Source::World)] {
            g.settings.taste.scenes = scenes;
            g.story.castle_ms = 1;
            g.roll_camera(&h, 16);
            h.camera_do(|cam| cam.begin_cutscene());
            assert_eq!(source(), Source::Still);
            // One film is over, and the scene goes on.
            g.release_shot(&h);
            for _ in 0..3 {
                g.roll_camera(&h, 16);
                assert_eq!(source(), between);
            }
            g.story.castle_ms = 0;
            g.roll_camera(&h, 16);
            assert_eq!(source(), Source::World);
        }
    }

    #[test]
    #[ignore = "A conversation in the separate VTM_DATA copy"]
    fn a_scene_has_one_shape_from_its_first_picture_to_its_last() {
        use vtm_game::camera::FrameDelta;
        use vtm_platform::input::{Input, InputConfig};
        let mut start = Campaign::default();
        start.floor = 3;
        let (mut g, h) = crate::gate::performance_check::rehearsal(start);
        let mut input = Input::new(InputConfig {
            game_size: (1280, 720),
            ..Default::default()
        });
        // The story first, then the camera, as in the game.
        let mut next = |g: &mut Gate| {
            g.update(&h, &mut input, 16);
            h.run(|r, i| {
                let (real_ms, game_ms) = (16, 16);
                let mut camera = std::mem::take(&mut r.camera);
                camera.update(
                    &crate::game::View::of(r, i),
                    FrameDelta { real_ms, game_ms },
                );
                r.camera = camera;
                (r.camera.source(), r.camera.shape())
            })
            .unwrap()
        };
        let play = (0..5).map(|_| next(&mut g)).last().unwrap();
        assert_eq!(play.0, Source::World);
        g.story.queued = Some(Cue::Ahzra);
        let scene: Vec<_> = (0..200)
            .map(|_| next(&mut g))
            .skip_while(|p| p.0 == Source::World)
            .collect();
        assert!(scene.len() > 100, "{} pictures", scene.len());
        // Wider than play, and the same in every picture.
        assert!(scene[0].1 < play.1 * 0.99 || scene[0].1 > play.1 * 1.01);
        for (n, p) in scene.iter().enumerate() {
            assert_eq!(p.1, scene[scene.len() - 1].1, "picture {n} {:?}", p.0);
        }
        // And play gets its own back at once.
        g.story.talk = None;
        g.release_shot(&h);
        let over = (0..60)
            .map(|_| next(&mut g))
            .find(|p| p.0 == Source::World)
            .unwrap();
        assert_eq!(over.1, play.1);
    }

    #[test]
    fn the_last_picture_before_a_journey_is_black_and_without_buttons() {
        use crate::gate::ui::check::stage::{AWAY, Stage};
        let (mut g, h) = scene(Fill::Plain);
        for scenes in [0, 1] {
            g.settings.taste.scenes = scenes;
            for journey in [false, true] {
                g.reload = None;
                g.story.castle_ms = 1;
                g.roll_camera(&h, 16);
                // The same tick ends the scene and either leads elsewhere or back into play.
                g.story.castle_ms = 0;
                g.reload = journey.then(Campaign::default);
                g.roll_camera(&h, 16);
                assert_eq!(g.departs(), journey);
                let mut stage = Stage::bare();
                stage.draw(&mut g, AWAY);
                let shown = stage.picture();
                let mut pixels = shown.rgba.chunks_exact(4);
                assert_eq!(pixels.all(|p| p[..3] == [0; 3]), journey);
                assert_eq!(g.hud.regions().next().is_none(), journey);
            }
        }
    }

    #[test]
    #[ignore = "Conversations in the separate VTM_DATA copy"]
    fn a_talk_begun_by_hand_opens_from_black() {
        use vtm_platform::input::{Input, InputConfig};
        let (mut g, h) =
            crate::gate::performance_check::rehearsal(crate::gate::lighting::scene(false));
        let mut input = Input::new(InputConfig {
            game_size: (1280, 720),
            ..Default::default()
        });
        let shape = || h.run(|r, _| r.camera.shape()).unwrap();
        for _ in 0..5 {
            g.update(&h, &mut input, 16);
        }
        let play = shape();
        let mut begun = 0;
        for i in 0..g.sites.len() {
            // A door leads out of the place, and nothing happens here any more after that.
            let talks =
                matches!(g.sites[i].kind, SiteKind::Prague(v) if !matches!(v, Visit::Door(_)));
            if !talks {
                continue;
            }
            g.use_site(&h, i);
            // Whoever stands near begins inside `use_site` here. In the game that is a part of the tick.
            if g.cinematic() || g.walk.is_none() {
                g.story.talk = None;
                continue;
            }
            for _ in 0..1200 {
                g.update(&h, &mut input, 33);
                if g.cinematic() || g.walk.is_none() {
                    break;
                }
            }
            if g.cinematic() {
                begun += 1;
                assert_eq!(
                    g.story.lens.veil(),
                    Some(0xff00_0000),
                    "{}",
                    g.sites[i].name
                );
                assert_ne!(shape(), play, "{}", g.sites[i].name);
                break;
            }
        }
        assert!(begun > 0);
    }

    /// The field of a fight stays as it is until the first word after it. Only then the picture cuts.
    #[test]
    #[ignore = "Conversations in the separate VTM_DATA copy"]
    fn a_scene_after_a_fight_opens_with_its_first_word() {
        use vtm_platform::input::{Input, InputConfig};
        let heart = crate::gate::turns::before(Cue::HeartChoice).unwrap();
        let street = Campaign::default().enter(Room::Night, 0);
        for (cue, room) in [(Cue::HeartChoice, heart), (Cue::Collapse, street)] {
            let (mut g, h) = crate::gate::performance_check::rehearsal(room);
            let mut input = Input::new(InputConfig {
                game_size: (1280, 720),
                ..Default::default()
            });
            let shape = || h.run(|r, _| r.camera.shape()).unwrap();
            (g.story.queued, g.story.talk) = (None, None);
            for _ in 0..5 {
                g.update(&h, &mut input, 16);
            }
            assert!(!g.cinematic(), "{cue:?}");
            let play = shape();
            g.story.queued = Some(cue);
            let mut quiet = 0;
            loop {
                g.update(&h, &mut input, 33);
                if g.story.talk.is_some() {
                    break;
                }
                quiet += 33;
                assert!(g.cinematic() && quiet < 4_000, "{cue:?} {quiet}");
                assert_eq!(g.story.lens.veil(), None, "{cue:?} {quiet}");
                assert_eq!(shape(), play, "{cue:?} {quiet}");
            }
            assert!(quiet > 1_900, "{cue:?} {quiet}");
            assert_eq!(g.story.lens.veil(), Some(0xff00_0000), "{cue:?}");
            assert_ne!(shape(), play, "{cue:?}");
        }
    }

    #[test]
    fn the_original_camera_has_no_black() {
        let (mut g, h) = scene(Fill::Plain);
        g.settings.taste.scenes = 1;
        g.story.castle_ms = 1;
        for _ in 0..10 {
            g.roll_camera(&h, 16);
            assert_eq!(g.story.lens.veil(), None);
        }
        assert!(!g.subtitled());
    }

    #[test]
    #[ignore = "Film through the glass wall of the office in the separate VTM_DATA copy"]
    fn the_office_window_stops_the_camera() {
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut game = vtm_game::world::Install::open(std::path::Path::new(&root)).unwrap();
        let mut scenes = crate::gate::prague::campaign_scenes();
        let (_, level, scene) = scenes.find(|s| s.0 == Room::Place(98)).unwrap();
        let world = game
            .chronicle_location(level.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .unwrap();
        let mut run = crate::game::rehearsal(&game, world);
        run.camera_walls = Some(vtm_game::camera::collision::Walls::new(&run.world.level));
        let view = crate::game::View::of(&run, &game);
        let space = view.tactical_space().unwrap();
        // From Orsi at the window to the other side of the glass, and through the room.
        let (orsi, out, desk) = ([8., 489., 1669.], [303., 245., 1882.], [60., 700., 1660.]);
        assert_ne!(space.limit(orsi, out, 4.), out);
        assert_eq!(space.limit(orsi, desk, 4.), desk);
        // The pane that breaks later is a thing, and it closes the room as well.
        let christof = [47., 645., 1660.];
        for x in [-100., 8., 103.] {
            let outside = [x, 354., 1633.];
            assert!(space.limit(christof, outside, 4.)[1] > 440.);
        }
    }
}
