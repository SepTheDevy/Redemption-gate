//! Feeding.

use std::collections::BTreeMap;
use vtm_platform::draws::{self, fam};

use vtm_script::natives::actor::Magnitude;

use super::Disciplines;
use super::rules::{effect, feeding, kind, stat};
use super::world::{Bark, DisciplineWorld, EndReason, FeedMotion, FeedStage, Flag, Id};
use crate::rpg::combat::types::{ActorKind, unit};

/// One running feed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feed {
    pub victim: Id,
    /// The feeder's `Feed` level (0 without the discipline).
    pub level: i32,
    pub gentle: bool,
    pub start_ms: u64,
    pub next_drain_ms: u64,
    pub interval_ms: u64,
    /// The id of the feed's own `ef_restrain` on the victim (0 for a gentle feed).
    pub restraint: i32,
    /// An AI feeder's stop time.
    pub stop_at: Option<u64>,
}

/// The feeds, approaches and feeding motions of every actor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FeedingState {
    pub feeds: BTreeMap<Id, Feed>,
    /// Feeder → (victim, the time of the next reach test) while the feeder walks to it.
    pub approaching: BTreeMap<Id, (Id, u64)>,
    /// The end of a feeder's stop or kill motion.
    pub motion_until: BTreeMap<Id, u64>,
}

/// §8.1 rev 12: the start of a feed sets the feeder's next-action time to the start + 1,000 ms.
pub const START_BUSY_MS: u64 = 1_000;

/// How a feed ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedEnd {
    Released,
    Killed,
}

impl Disciplines {
    /// The running feed of a feeder.
    pub fn feed_of(&self, f: Id) -> Option<Feed> {
        self.feeding.borrow().feeds.get(&f).copied()
    }

    /// The feeder of a victim being fed on.
    pub fn feeder_of(&self, v: Id) -> Option<Id> {
        self.feeding
            .borrow()
            .feeds
            .iter()
            .find(|(_, x)| x.victim == v)
            .map(|(f, _)| *f)
    }

    fn in_feeding_motion<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id) -> bool {
        let st = self.feeding.borrow();
        st.feeds.contains_key(&f) || st.motion_until.get(&f).is_some_and(|&t| w.now_ms() < t)
    }

    /// `Feed(victim)`: whether the feeding approach started.
    pub fn feed<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id, v: Id) -> bool {
        if self.in_feeding_motion(w, f) {
            // §8.1 rev 12: in the first second of a feed and during a stop or kill motion the feeder cannot
            // act: a Feed does nothing and still gives true. Later a victim that qualifies ends the running feed as
            // `StopFeeding` does and starts nothing (true); one that does not qualify changes nothing.
            if w.now_ms() < w.action_time(f) || self.feed_of(f).is_none() {
                return true;
            }
            if self.refused(w, f, v) || w.flag(f, Flag::Dead) || w.flag(f, Flag::Restrained) {
                return false;
            }
            self.stop_feeding(w, f);
            return true;
        }
        if self.refused(w, f, v) {
            return false;
        }
        if w.now_ms() < w.action_time(f) || w.flag(f, Flag::Dead) || w.flag(f, Flag::Restrained) {
            return false;
        }
        // §8.1 rev 9: the request always starts the approach walk towards the victim's position; the reach test in
        // the request (rev 5) then begins the feeding at once (a victim in reach is fed in this tick, without moving:
        // the start of the feeding stops that walk), else it is made every 250 ms of the approach.
        let walking = w.approach(f, v, feeding::REACH);
        if w.in_feeding_reach(f, v) {
            if walking {
                self.feeding
                    .borrow_mut()
                    .approaching
                    .insert(f, (v, w.now_ms()));
            }
            self.begin_feed(w, f, v);
            return true;
        }
        if walking {
            // §8.1: only an approach of more than 300 units runs; a running approach whose feeder may bark at that
            // time makes one draw (a bark with chance 0.2), a walking approach none. The distance is the 3-D one of
            // the two positions, as the run choice of a click.
            let d = distance(w.position(f), w.position(v));
            if d > feeding::RUN_DISTANCE && w.can_bark(f) {
                let u = draws::tagged(fam::DISC_FEED_CHASE_BARK, || unit(w.next_rand()));
                if u < feeding::CHASE_BARK_CHANCE {
                    w.bark(f, Bark::FeedChase);
                }
            }
            let next = w.now_ms() + feeding::REACH_CHECK_MS;
            self.feeding.borrow_mut().approaching.insert(f, (v, next));
            return true;
        }
        false
    }

    /// The refusals of a `Feed` that depend on the victim: the victim is the feeder
    /// or the one it already walks to, is ethereal or `NOFEED` (or the feeder ethereal), is fed on or feeds, a ghoul's
    /// victim is no vampire, the victim cannot be fed, or a full feeder meets a `TALKTO` / `NEUTRAL` victim (its
    /// "full" bark).
    fn refused<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id, v: Id) -> bool {
        if v == f || self.feeding.borrow().approaching.get(&f).map(|x| x.0) == Some(v) {
            return true;
        }
        if w.flag(f, Flag::Ethereal) || w.flag(v, Flag::Ethereal) || w.flag(v, Flag::NoFeed) {
            return true;
        }
        if self.feeder_of(v).is_some() || self.feed_of(v).is_some() {
            return true;
        }
        if w.actor_kind(f) == ActorKind::Ghoul && w.actor_kind(v) != ActorKind::Vampire {
            return true;
        }
        // `natives actor` §7.2: a victim without an animation set or (not a player) without the "being fed" motion
        // then also gets `THING_AF_NOFEED` for good (O `lv_mon1` t = 266: the half corpse `#77`, `ai` rev 25 §7.2).
        if !w.can_be_fed(v) {
            w.set_flag(v, Flag::NoFeed, true);
            return true;
        }
        if (w.flag(v, Flag::TalkTo) || w.flag(v, Flag::Neutral))
            && w.stat(f, stat::BLOOD) >= w.stat(f, stat::BLOOD_POOL)
        {
            w.bark(f, Bark::Full);
            return true;
        }
        false
    }

    /// The feeder has reached the victim: the feeder faces the victim, the resist roll, the stop of the
    /// approach walk (and of a walking victim's walk), then the feed.
    pub fn begin_feed<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id, v: Id) {
        let walked = self.feeding.borrow_mut().approaching.remove(&f).is_some();
        let level = self.discipline_level(f, "feed").max(0);
        let gentle = w.is_player_character(f) && !self.is_frenzied(f) && w.friends(f, v);
        // §8.3 rev 9 "Facing": the feeder turns at once to face the victim's position, before the resist roll.
        w.face(f, w.position(v));
        if !gentle {
            let may_resist = !w.ai_dazed(v)
                && !w.friends(f, v)
                && !w.flag(v, Flag::TalkTo)
                && !w.flag(v, Flag::Neutral)
                && w.holds_weapon(v)
                && !w.pedestrian(v);
            if may_resist {
                let chance = feeding::chance(
                    level,
                    w.stat(f, stat::WITS),
                    w.stat(v, stat::WITS),
                    self.effects_value(v, kind::FEEDPROT, 0),
                );
                let u = draws::tagged(fam::DISC_FEED_RESIST, || unit(w.next_rand()));
                w.ai_attacked(v, f);
                if !feeding::goes_ahead(u, chance) {
                    // §8.1 rev 9: a resisted feed stops the feeder's walk at the same point.
                    if walked {
                        w.stop_walking(f);
                    }
                    if let Some(ms) = w.motion(f, FeedMotion::Recoil, false) {
                        w.set_action_time(f, w.now_ms() + ms);
                    }
                    return;
                }
            }
        }
        // §8.1 rev 9: the approach walk stops here, after the facing turn and the resist roll and before the rest
        // of §8.3 (its stop foley and the feeder's standard motion); a walking victim's walk stops the same way, also
        // before a gentle feed's refusal.
        if walked {
            w.stop_walking(f);
        }
        if w.is_walking(v) {
            w.stop_walking(v);
        }
        if gentle && w.stat(v, stat::BLOOD) <= feeding::GENTLE_FLOOR {
            w.bark(v, Bark::PartyFeedNo);
            return;
        }
        let restraint = if gentle { 0 } else { self.restrain(w, v, f) };
        let pf = w.position(f);
        let rows = w.rows(f);
        let fwd = rows[1];
        let d = if gentle {
            feeding::GENTLE_DISTANCE
        } else {
            feeding::NORMAL_DISTANCE
        };
        let pos = [pf[0] + d * fwd[0], pf[1] + d * fwd[1], pf[2] + d * fwd[2]];
        let vrows = if gentle {
            // Facing the feeder.
            [
                [-rows[0][0], -rows[0][1], -rows[0][2]],
                [-fwd[0], -fwd[1], -fwd[2]],
                rows[2],
            ]
        } else {
            rows
        };
        w.place(v, pos, vrows);
        let m = if gentle {
            FeedMotion::FeedWrist
        } else {
            FeedMotion::Feed
        };
        w.motion(f, m, false);
        w.motion(v, m, true);
        // Rev 6: a gentle start plays the victim's `vox_partyfeedok`, then, as every feed start, the
        // feeder's `kiss`.
        if gentle {
            w.bark(v, Bark::PartyFeedOk);
        }
        w.bark(f, Bark::Kiss);
        // §8.3 rev 9 "Draws at the start": the victim's brain takes the feeder as its target, then
        // every feeder with an AI class, the controlled player character included, makes one draw for its feed time.
        w.ai_feed_victim(f, v);
        let u = w
            .has_ai_class(f)
            .then(|| draws::tagged(fam::AI_FEED_TIME, || unit(w.next_rand())));
        if let Some(u) = u {
            w.ai_feed_wait(f, u);
        }
        w.set_flag(f, Flag::Feeding, true);
        let now = w.now_ms();
        // §8.1 rev 12: the feeder cannot act in the first second of the feed.
        w.set_action_time(f, now + START_BUSY_MS);
        let interval = if w.flag(f, Flag::FastDrinker) {
            feeding::FAST_DRAIN_MS
        } else {
            feeding::DRAIN_MS
        };
        let stop_at = u.zip(w.ai_feed_duration(f)).map(|(u, lf)| {
            let base = if w.in_party(f) {
                feeding::PARTY_STOP_MS
            } else {
                feeding::AI_STOP_MS
            };
            now + (base + u * f64::from(lf)) as u64
        });
        self.feeding.borrow_mut().feeds.insert(
            f,
            Feed {
                victim: v,
                level,
                gentle,
                start_ms: now,
                next_drain_ms: now + interval,
                interval_ms: interval,
                restraint,
                stop_at,
            },
        );
        w.actor_feed(f, v, FeedStage::Start);
    }

    /// One update of a feeder: the approach's reach test every 250 ms, the AI stop time, the drains.
    pub fn update_feeding<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id) {
        let approaching = self.feeding.borrow().approaching.get(&f).copied();
        if let Some((v, next)) = approaching
            && w.now_ms() >= next
        {
            if w.in_feeding_reach(f, v) {
                self.begin_feed(w, f, v);
            } else if let Some(x) = self.feeding.borrow_mut().approaching.get_mut(&f) {
                x.1 = w.now_ms() + feeding::REACH_CHECK_MS;
            }
        }
        let Some(feed) = self.feed_of(f) else {
            return;
        };
        let now = w.now_ms();
        // §8.4 rev 12: the feed ends when the victim no longer exists, is no actor or is in another world than the
        // feeder, at the feeder's next drain time.
        if now >= feed.next_drain_ms && !w.feed_victim_present(f, feed.victim) {
            self.finish_feed(w, f, feed, false);
            return;
        }
        // §8.3 rev 11: the stop time is the feeder's next think step; the controlled character makes none, so
        // it feeds on; a feeder that is no longer controlled stops at the stored time, or in its next update when
        // that time has passed.
        if feed.stop_at.is_some_and(|t| now >= t) && !w.is_controlled(f) {
            self.stop_feeding(w, f);
            return;
        }
        if now >= feed.next_drain_ms {
            // The next drain counts from the game time of this one, as the over-time effects do.
            if let Some(x) = self.feeding.borrow_mut().feeds.get_mut(&f) {
                x.next_drain_ms = now + x.interval_ms;
            }
            self.drain(w, f, feed);
        }
    }

    /// One drain: the feeder's gain (also at a killing drain), then, on a drain that neither kills nor
    /// stops the feed, the two bark draws and the victim's loss.
    fn drain<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id, feed: Feed) {
        let v = feed.victim;
        let vb = w.stat(v, stat::BLOOD);
        let gain = || {
            let g = feeding::DRAIN * w.stat(f, stat::BLOOD_RATING);
            self.start_effect(w, f, effect::INCREASE_BLOOD, Magnitude::Value(g), 0, 0);
        };
        // Rev 6: the gentle stop test comes before anything else of the drain: the ending drain gives the
        // feeder no blood, takes none from the victim and makes no draw; it plays the victim's `vox_partyfeedstop`
        // and ends the feed.
        if feed.gentle && vb - feeding::DRAIN <= feeding::GENTLE_FLOOR {
            w.bark(v, Bark::PartyFeedStop);
            self.finish_feed(w, f, feed, false);
            return;
        }
        if w.flag(v, Flag::Dead) || (!feed.gentle && vb - feeding::DRAIN <= 0.0) {
            gain();
            self.feed_kill(w, f, v);
            return;
        }
        gain();
        let sound = draws::family(fam::DISC_FEEDING_SOUND);
        if unit(w.next_rand()) < feeding::BARK_CHANCE {
            w.bark(f, Bark::Suck);
        }
        let drain = unit(w.next_rand());
        drop(sound);
        if drain < feeding::BARK_CHANCE {
            w.bark(v, Bark::BloodPointDrain);
        }
        self.start_effect(
            w,
            v,
            effect::DECREASE_BLOOD,
            Magnitude::Value(-feeding::DRAIN),
            0,
            0,
        );
        w.ai_attacked(v, f);
        w.actor_feed(f, v, FeedStage::InProgress);
    }

    /// The clip-end event (tag type 19, `animation` §10) of actor `a`: a feeder or victim of a running feed plays
    /// its feeding motion again (§8.3 rev 11 "Motions": the feeder `feeding` / `feedingwrist`, the victim `draining` /
    /// `drainingwrist`), after the start clip and at each end.
    pub fn feeding_clip_end<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        let (feed, victim_side) = match self.feed_of(a) {
            Some(feed) => (feed, false),
            None => match self.feeder_of(a).and_then(|f| self.feed_of(f)) {
                Some(feed) => (feed, true),
                None => return,
            },
        };
        let m = if feed.gentle {
            FeedMotion::FeedingWrist
        } else {
            FeedMotion::Feeding
        };
        w.motion(a, m, victim_side);
    }

    /// The kill of a feed: the victim dies, the feeder (also a dead one, rev 12) plays its kill motion (its
    /// head's motion stopping with it, the world's part) and its `detach` foley, then, when it may bark, its kill bark.
    fn feed_kill<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id, v: Id) {
        self.feeding.borrow_mut().feeds.remove(&f);
        w.set_flag(f, Flag::Feeding, false);
        w.kill(v, f);
        let ms = w.motion(f, FeedMotion::Kill, false);
        w.motion(v, FeedMotion::Kill, true);
        if let Some(ms) = ms {
            let until = w.now_ms() + ms;
            w.set_action_time(f, until);
            self.feeding.borrow_mut().motion_until.insert(f, until);
        }
        w.bark(f, Bark::Detach);
        let innocent = w.flag(f, Flag::HumanityTrack) && w.flag(v, Flag::HumanityLoss);
        w.bark(
            f,
            if innocent {
                Bark::EndFeedKillInnocent
            } else {
                Bark::EndFeedKill
            },
        );
        w.actor_feed(f, v, FeedStage::StopKilled);
    }

    /// The release of a feed: the stop motions (the feeder's, its head's motion stopping with it, the world's
    /// part, and its `detach` foley, unless it is dead, rev 12), the feed's restraint ends, the feeder's end bark when
    /// it may bark (`vox_endfeed` after a gentle feed, `vox_endfeedwrist` after a normal one), the victim's AI is
    /// alarmed.
    fn finish_feed<W: DisciplineWorld + ?Sized>(
        &self,
        w: &W,
        f: Id,
        feed: Feed,
        feeder_dead: bool,
    ) {
        let v = feed.victim;
        self.feeding.borrow_mut().feeds.remove(&f);
        w.set_flag(f, Flag::Feeding, false);
        if feed.restraint != 0 {
            self.end_effect(w, v, feed.restraint, EndReason::Removed);
        }
        let m = if feed.gentle {
            FeedMotion::ReleaseWrist
        } else {
            FeedMotion::Release
        };
        if !feeder_dead {
            let ms = w.motion(f, m, false);
            if let Some(ms) = ms {
                let until = w.now_ms() + ms;
                w.set_action_time(f, until);
                self.feeding.borrow_mut().motion_until.insert(f, until);
            }
            w.bark(f, Bark::Detach);
        }
        if w.exists(v) {
            w.motion(v, m, true);
        }
        w.bark(
            f,
            if feed.gentle {
                Bark::EndFeed
            } else {
                Bark::EndFeedWrist
            },
        );
        w.ai_attacked(v, f);
        // `ai` §7.4: the feed ended; the victim's brain becomes afraid of the feeder or drops its target.
        w.ai_feed_ended(f, v);
        w.actor_feed(f, v, FeedStage::Stopped);
    }

    /// The feeding rows of a cancelled action: a feeder's
    /// feeding ends as `StopFeeding`, and a victim's cancel ends its feeder's feed the same way, each only while the
    /// cancelled actor can act (not in the first 1,000 ms of the feed, not during a stop or kill motion, not dead or
    /// restrained: the victim of a normal feed cannot); an approach to feed ends. Whether a feed or an approach ended.
    pub fn cancel_feeding<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) -> bool {
        let can_act = w.now_ms() >= w.action_time(a)
            && !w.flag(a, Flag::Dead)
            && !w.flag(a, Flag::Restrained);
        if self.feed_of(a).is_some() {
            if can_act {
                self.stop_feeding(w, a);
            }
            return can_act;
        }
        if let Some(f) = self.feeder_of(a) {
            if can_act {
                self.stop_feeding(w, f);
            }
            return can_act;
        }
        self.feeding.borrow_mut().approaching.remove(&a).is_some()
    }

    /// The death of a feeder: the feed ends as `StopFeeding` does, with the kill chance for a victim of
    /// a normal feed; when the victim is not killed the dead feeder plays no stop motion and no `detach`; when it is,
    /// the dead feeder plays the kill as a living one does. The victim is released.
    pub(super) fn feeder_died<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id) {
        self.feeding.borrow_mut().approaching.remove(&f);
        let Some(feed) = self.feed_of(f) else {
            return;
        };
        if !feed.gentle && self.kill_chance_kills(w, feed) {
            self.feed_kill(w, f, feed.victim);
            return;
        }
        self.finish_feed(w, f, feed, true);
    }

    /// The kill chance of a normal feed's stop: one draw when the victim's blood is below the threshold.
    fn kill_chance_kills<W: DisciplineWorld + ?Sized>(&self, w: &W, feed: Feed) -> bool {
        let t = feeding::kill_threshold(feed.level);
        let b = w.stat(feed.victim, stat::BLOOD);
        b < t
            && feeding::killed_at_stop(
                b,
                draws::tagged(fam::DISC_FEED_STOP, || unit(w.next_rand())),
                t,
            )
    }

    /// `StopFeeding`, also the cancel of the feeding action.
    pub fn stop_feeding<W: DisciplineWorld + ?Sized>(&self, w: &W, f: Id) -> Option<FeedEnd> {
        self.feeding.borrow_mut().approaching.remove(&f);
        let Some(feed) = self.feed_of(f) else {
            // Quirk: the stop motion plays, the actor is busy for its length, its current action is cleared.
            if let Some(ms) = w.motion(f, FeedMotion::Release, false) {
                w.set_action_time(f, w.now_ms() + ms);
            }
            w.cancel_action(f);
            return None;
        };
        if !feed.gentle && self.kill_chance_kills(w, feed) {
            self.feed_kill(w, f, feed.victim);
            return Some(FeedEnd::Killed);
        }
        self.finish_feed(w, f, feed, false);
        Some(FeedEnd::Released)
    }
}

/// The 3-D distance of two positions.
fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}
