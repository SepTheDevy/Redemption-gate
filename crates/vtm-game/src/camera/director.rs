//! The film camera for conversations. Every line gets a short list of takes. [`plan`] decides like an editor who has
//! read the script, [`set`] finds the places for the lens that the real room allows, and [`moves`] sends it on its way.
//!
//! Nothing here depends on game data. The room is asked through [`CameraWorld`].
mod film;
mod moves;
mod plan;
mod set;
mod shots;
mod watch;
mod wish;

use super::pose::{Vec3, length, normalise, sub};
use super::{CameraWorld, SpeakerPose, ThingId};
use crate::rpg::conversation::reading::Reading;
use film::half_tan;
pub use film::{Arm, Ease, Frame, Key, Rack, Take, compose, lens_ball, smooth, sway};
pub(crate) use plan::Dice;
use plan::{Idea, Past, Role, Who};
pub use set::front;
use set::{Body, Pick, Room, Set};
pub(super) use set::{CROWN, head, way_to};
pub use shots::{Angle, Kind, Move};
pub(super) use watch::{seen, shows};
pub use wish::Wish;

/// The free part of the picture. The text takes the rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub aspect: f32,
    /// Covered at the bottom, as a part of the height.
    pub foot: f32,
}

impl Layout {
    /// The height for the eyes, -1 to 1: near the upper third, higher when the text needs more room.
    fn eyes(&self, kind: Kind) -> f32 {
        let y = match kind {
            Kind::Vista => 0.02,
            Kind::Wide => 0.14,
            Kind::Full => 0.46,
            Kind::Two => 0.26,
            Kind::Profile | Kind::Close => 0.24,
            Kind::Over | Kind::Medium => 0.32,
            Kind::Face => 0.14,
            Kind::Eyes => 0.06,
            Kind::Above => 0.2,
            Kind::Along => 0.3,
        };
        let lifted = y + (self.foot - 0.16).max(0.) * 1.35;
        // The top of the head stays in the picture. Only the closest views may cut the hair.
        let most = if kind.near() { 1.14 } else { 1. } - 18. / kind.half();
        let framed = lifted.min(most.max(y));
        if !kind.near() || self.foot <= 0. {
            return framed;
        }
        // Whoever talks shows the mouth, some ten units under the eyes, above the text.
        framed.max((2. * self.foot - 0.94 + 10. / kind.half()).min(0.5))
    }
}

/// What happens in the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    Line,
    /// The player picks an answer. The actor is the one who will give it.
    Choice,
    /// The scene goes on without words.
    Silence,
    /// The same, and the actor does something with their hands.
    Deed,
}

/// A take that the script of a scene asks for. What it leaves open the planner decides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    /// Milliseconds after the line began.
    pub at: u32,
    /// Nobody means the speaker.
    pub who: Option<ThingId>,
    pub kind: Option<Kind>,
    pub angle: Option<Angle>,
    pub act: Option<Move>,
    /// The size of the move, 1 as usual.
    pub power: f32,
    /// Travel there within this time instead of a cut.
    pub flow: Option<u32>,
}

/// One line of a conversation.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub actor: ThingId,
    pub listener: Option<ThingId>,
    pub crowd: &'a [ThingId],
    pub pose: SpeakerPose,
    /// How long it is still heard, and how much of it is already over.
    pub ms: u32,
    pub begun: u32,
    /// The running view shows nobody any more. The next one begins at once.
    pub cut: bool,
    pub beat: Beat,
    pub layout: Layout,
    pub reading: &'a Reading,
    /// Who speaks after it.
    pub next: Option<ThingId>,
    /// The talk ends with it.
    pub last: bool,
    /// How much of the talk is over, 0 to 1.
    pub progress: f32,
    /// Who is named in it and stands in the room, and after how many milliseconds.
    pub mentions: &'a [(u32, ThingId)],
    /// What the original game showed when the line began.
    pub wish: Option<Wish>,
    pub orders: &'a [Order],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    who: ThingId,
    kind: Kind,
    /// From the subject to the lens.
    way: Vec3,
    half: f32,
}

impl Shown {
    fn of(take: &Take, age: f32) -> Self {
        let arm = sub(take.frame(age, 1.).eye, take.anchor);
        Shown {
            who: take.subject,
            kind: take.kind,
            way: normalise(arm),
            half: length(arm) * half_tan(take.keys[1].lens),
        }
    }
}

/// Remembers a conversation from line to line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Director {
    /// The side of the two people on which the camera stays, so that they keep looking at each other.
    side: Option<Vec3>,
    lines: u32,
    since_wide: u32,
    reverses: u32,
    recent: Vec<(ThingId, Kind)>,
    /// From where they were seen.
    ways: Vec<(ThingId, Vec3)>,
    act: Option<Move>,
    vertigo: bool,
    eyes: bool,
    /// The hero is thinking about an answer.
    choosing: bool,
}

impl Director {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    /// The original camera took over. The next line starts afresh, but on the same side.
    pub fn interrupted(&mut self) {
        self.since_wide = 0;
        self.choosing = false;
    }
    pub fn lines(&self) -> u32 {
        self.lines
    }

    /// The takes of the next line. `now` is the running take and how long it has been seen. It goes on until the first
    /// new take starts, and when there is none.
    pub fn direct(
        &mut self,
        world: &dyn CameraWorld,
        line: &Line,
        now: Option<(Take, f32)>,
    ) -> Vec<Take> {
        if line.beat == Beat::Choice
            && self.choosing
            && now.is_some_and(|n| n.0.subject == line.actor)
        {
            return Vec::new();
        }
        let seed = self.lines.wrapping_mul(31).wrapping_add(line.actor.0 * 7);
        let room = Room {
            world,
            layout: line.layout,
            people: line
                .crowd
                .iter()
                .filter_map(|&id| Body::of(world, id))
                .collect(),
            actor: line.actor,
            pose: line.pose,
            seed,
            ways: std::mem::take(&mut self.ways).into(),
        };
        let Some(set) = Set::new(&room, line.actor, line.listener) else {
            return Vec::new();
        };
        self.choosing = line.beat == Beat::Choice;
        let side = self.side.unwrap_or_else(|| set.better_side());
        let mut dice = Dice(seed ^ 0x51f1_5eed);
        let mut past = Past {
            first: self.lines == 0,
            now,
            last: now.map(|(t, age)| Shown::of(&t, age)),
            recent: std::mem::take(&mut self.recent),
            act: self.act,
            since_wide: self.since_wide,
            reverses: self.reverses,
            vertigo: self.vertigo,
            eyes: self.eyes,
            others: set.audience(),
            pair: set.other.is_some(),
        };
        self.lines += 1;
        let plan = plan::parts(line, &past, &mut dice);
        let mut takes: Vec<Take> = Vec::new();
        for part in plan {
            let (who, set) = match part.who {
                Who::Actor => (line.actor, Some(set)),
                Who::Listener => {
                    let alone = || Set::new(&room, line.listener?, None);
                    let who = line.listener.unwrap_or(line.actor);
                    (who, set.turned().or_else(alone))
                }
                Who::Other(id) => (id, Set::new(&room, id, Some(line.actor))),
            };
            let Some(set) = set else { continue };

            let ideas = plan::ideas(&part, line, &past, (who, room.pose_of(who)), &mut dice);
            let flows =
                part.flow.is_some() && now.is_some() || !takes.is_empty() && part.flow.is_some();
            let last = past.last.filter(|_| !flows);
            let found = best(&set, &ideas, side, last);

            let Some((idea, pick)) = found else { continue };
            let before = takes
                .last()
                .map(|t| (*t, (part.start - t.start) as f32))
                .or(now.map(|(t, age)| (t, age + part.start as f32)));
            let hand = if dice.roll() < 0.5 { 1. } else { -1. };
            let take = moves::take(&set, &idea, &pick, &part, side, before, hand);
            // Remember what was seen.
            if take.kind.open() && take.kind != Kind::Full {
                self.since_wide = 0;
            } else {
                self.since_wide += 1;
            }
            let matching = past
                .last
                .is_some_and(|l| l.who != who && l.kind == take.kind);
            self.reverses = if matching { self.reverses + 1 } else { 0 };
            self.act = Some(take.act);
            self.vertigo |= take.act == Move::Vertigo;
            self.eyes |= take.kind == Kind::Eyes;
            past.recent.push((who, take.kind));
            if past.recent.len() > 4 {
                past.recent.remove(0);
            }
            {
                let mut ways = room.ways.borrow_mut();
                ways.push((who, pick.way));
                if ways.len() > 7 {
                    ways.remove(0);
                }
            }
            past.last = Some(Shown {
                who,
                kind: take.kind,
                way: pick.way,
                half: pick.half,
            });
            past.act = self.act;
            past.since_wide = self.since_wide;
            past.reverses = self.reverses;
            past.vertigo = self.vertigo;
            past.eyes = self.eyes;
            if matches!(part.role, Role::Lead) {
                debug_assert!(take.start > 0);
            }
            takes.push(take);
        }
        self.recent = past.recent;
        self.ways = room.ways.take();
        if let Some(t) = takes.first_mut() {
            if now.is_none() {
                t.start = 0;
                t.flow = None;
            }
            // Keep the side of the first real view for the whole conversation.
            self.side = self.side.or(Some(side));
        }
        takes
    }
}

/// The place of someone's head, and whether they lie on the ground or a bed.
pub fn face(world: &dyn CameraWorld, id: ThingId) -> Option<(Vec3, bool)> {
    let lies = set::lying(world, id).is_some();
    set::head(world, id).map(|p| (p, lies))
}

/// The first ideas are the best ones for the story. A bad place in the room can speak against them.
fn best(set: &Set, ideas: &[Idea], side: Vec3, last: Option<Shown>) -> Option<(Idea, Pick)> {
    let hand = set.hand(side);
    let mut best: Option<(Idea, Pick)> = None;
    let mut look = |ideas: &[Idea], hand: f32, less: f32| {
        for (n, idea) in ideas.iter().enumerate() {
            let lost = less + 13. * n as f32;
            if best.as_ref().is_some_and(|b| b.1.score > 118. - lost) {
                break;
            }
            let floor = best.as_ref().map_or(f32::MIN, |b| b.1.score + lost);
            if let Some(mut p) = set.search(idea.kind, idea.angle, hand, last, floor) {
                p.score -= lost;
                if best.as_ref().is_none_or(|b| p.score > b.1.score) {
                    best = Some((*idea, p));
                }
            }
        }
        best.as_ref().map_or(f32::MIN, |b| b.1.score)
    };
    if look(ideas, hand, 0.) > 25. {
        return best;
    }
    let plain = |kind, act| Idea {
        kind,
        angle: Angle::Level,
        act,
        weight: 0.,
        power: 1.,
    };
    let safe = [
        plain(Kind::Medium, Move::Push),
        plain(Kind::Close, Move::Arc),
        plain(Kind::Over, Move::Push),
        plain(Kind::Full, Move::Push),
        plain(Kind::Two, Move::Slide),
        plain(Kind::Wide, Move::Slide),
        plain(Kind::Above, Move::Push),
    ];
    if look(&safe, hand, 30.) < 0. {
        look(&safe, -hand, 60.);
    }
    best
}

#[cfg(test)]
mod tests;
