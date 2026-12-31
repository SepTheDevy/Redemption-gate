//! The passer-by on the Judith bridge: he comes closer, gives his blood and goes his way.
use super::super::acting::moves::{self, Spot};
use super::super::lens::Deed;
use super::*;
use crate::gate::turns::play_first;
use vtm_game::services::actor::ActorMovement;
use vtm_game::services::thing::Movement;

const MAN: usize = 72;
/// Where he meets the company, and where he leaves the bridge.
const MEETS: Pos = [396., -812., 8.];
const LEAVES: Pos = [390., -1752., -53.];
/// Units a second, as in the original.
const STROLLS: f32 = 40.;
/// Where somebody stops who wants to speak to him.
const ASIDE: f32 = 60.;
/// So far in front of the one who drinks the original puts the bitten one, with the back to him.
const CLOSE: f32 = 60.;
/// He stands there unaware for a moment. The picture comes up from black in that time.
const UNAWARE: u32 = 700;
/// A part begins this long before the last one ends, so nobody stands up straight in between.
const OVERLAP: u32 = 60;
/// Wilhem speaks up while Christof still drinks.
pub(super) const PARTS: u32 = 5_400;
/// Nobody waits longer than this for him to be gone.
const GONE: u32 = 40_000;

/// One part of a bite: the clip of the one who drinks, the clip of the other, and the sound that belongs to it.
struct Part {
    drinks: &'static str,
    bitten: &'static str,
    sound: &'static str,
}

const SEIZED: Part = Part {
    drinks: "feed",
    bitten: "embraced",
    sound: "kiss",
};
const DRUNK: Part = Part {
    drinks: "feeding",
    bitten: "draining",
    sound: "suck",
};
const FREED: Part = Part {
    drinks: "feedrelease",
    bitten: "feedreleased",
    sound: "detach",
};
/// The bite as the original plays it: he is seized, drunk from and let go.
const BITE: [Part; 5] = [SEIZED, DRUNK, DRUNK, DRUNK, FREED];

/// What the passer-by is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Passer {
    /// Christof stands behind him, for so long already.
    Met(u32),
    Held(Hold),
    /// He is on his way home, for so long already.
    Leaving(u32),
}

/// How far a bite has come.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hold {
    part: usize,
    ms: u32,
    long: u32,
    /// Whether this part has been heard. Nobody makes two sounds at once.
    heard: bool,
}

fn man(h: &Handle) -> Option<i32> {
    // Only the bridge has him, with a place at this number.
    h.run(|r, _| (r.gone.get(MAN) == Some(&false)).then(|| r.guid(MAN)))
        .flatten()
        .filter(|id| *id != 0)
}

/// The place in front of somebody who stands at `from` and looks towards `to`.
fn before(from: Pos, to: Pos) -> Spot {
    let yaw = moves::towards(from, to);
    let (y, x) = yaw.to_radians().sin_cos();
    Spot {
        at: [from[0] - y * CLOSE, from[1] + x * CLOSE, to[2]],
        yaw,
    }
}

impl Gate {
    /// Puts him where the story has left him.
    pub(in crate::gate) fn settle_passer(&mut self, h: &Handle) {
        let j = &self.campaign.journey;
        if j.room != Place(15) {
            return;
        }
        let (met, fed) = (j.story.lesson, j.story.fed);
        h.run(|r, _| {
            if fed {
                r.gone[MAN] = true;
            } else if met {
                world::place(r, MAN, MEETS);
            }
        });
    }

    /// He walks up while Wilhem still explains the hunt.
    pub(super) fn passer_comes(&mut self, h: &Handle) {
        if let Some(id) = man(h) {
            h.send_to_pos(id, MEETS, STROLLS);
        }
    }

    /// Christof bites him. It is only a picture: the blood has already been counted.
    pub(in crate::gate) fn passer_bitten(&mut self, h: &Handle) {
        self.stop(h);
        self.story.queued = Some(Cue::AfterFeed);
        if let Some(id) = man(h) {
            h.send_to_pos(id, Movement::position(h, id), STROLLS);
            self.story.originals.passer = Some(Passer::Met(0));
        }
    }

    /// The story is about the hunger of Christof, whoever leads the company.
    fn drinker(&self) -> usize {
        let id = self.player_id();
        (self.units.iter().position(|u| u.id == id)).unwrap_or(HERO)
    }

    /// Whether this person bites or is bitten. Nobody turns to somebody else in the middle of it.
    pub(super) fn bites(&self, key: usize) -> bool {
        matches!(
            self.story.originals.passer,
            Some(Passer::Met(_) | Passer::Held(_))
        ) && (key == MAN || key == self.units[self.drinker()].key)
    }

    /// The picture is black: the two stand as the bite needs it, and the camera is told what will happen.
    fn passer_met(&mut self, h: &Handle) {
        let hero = self.units[self.drinker()].key;
        let place = h.run(|r, _| {
            let from = r.world.things[hero].position;
            before(from, r.world.things[MAN].position)
        });
        let Some(mut spot) = place else {
            return;
        };
        spot.at = self.map.locate(spot.at).1;
        h.run(|r, _| {
            let at = r.world.things[hero].position;
            moves::put(r, hero, Spot { at, ..spot });
            moves::put(r, MAN, spot);
        });
        self.story.lens.deed = Some(Deed {
            cue: Cue::AfterFeed,
            name: "(he drinks)".to_owned(),
            pair: (hero, MAN),
            ms: PARTS,
        });
    }

    /// Both begin the same part in the same frame.
    fn passer_held(&self, h: &Handle, id: i32, part: usize) -> Hold {
        let hero = self.units[self.drinker()].id;
        let clips = [(hero, BITE[part].drinks), (id, BITE[part].bitten)];
        let long = (clips.iter()).filter_map(|&(who, clip)| play_first(h, who, &[clip]));
        Hold {
            part,
            ms: 0,
            long: long.min().unwrap_or(0).saturating_sub(OVERLAP),
            heard: false,
        }
    }

    /// The talk about him begins. He stays as long as he is held.
    pub(super) fn passer_leaves(&mut self, h: &Handle) {
        if !self.bites(MAN)
            && let Some(id) = man(h)
        {
            self.passer_goes(h, id);
        }
    }

    /// He goes on, and is gone at the end of the bridge.
    fn passer_goes(&mut self, h: &Handle, id: i32) {
        for who in [id, self.units[self.drinker()].id] {
            Animation::stop_action(h, who);
        }
        h.send_to_pos(id, LEAVES, STROLLS);
        self.story.originals.passer = Some(Passer::Leaving(0));
    }

    pub(super) fn passer_tick(&mut self, h: &Handle, dt: u32) {
        if self.campaign.journey.room != Place(15) {
            self.story.originals.passer = None;
            return;
        }
        let Some(id) = man(h) else {
            return;
        };
        self.follow_passer(h, id);
        let story = &self.story;
        let told = story.queued == Some(Cue::AfterFeed)
            || (story.talk.as_ref()).is_some_and(|t| t.cue == Cue::AfterFeed);
        if self.bites(MAN) && !told {
            // Whoever skips the scene lets go of him at once.
            return self.passer_goes(h, id);
        }
        let next = match self.story.originals.passer {
            Some(Passer::Met(ms)) if ms < UNAWARE => {
                if ms == 0 {
                    self.passer_met(h);
                }
                Passer::Met(ms + dt.max(1))
            }
            Some(Passer::Met(_)) => Passer::Held(self.passer_held(h, id, 0)),
            Some(Passer::Held(mut hold)) => {
                if !hold.heard {
                    hold.heard = self.bite_heard(h, self.drinker(), &[BITE[hold.part].sound]);
                }
                hold.ms += dt;
                if hold.ms < hold.long {
                    Passer::Held(hold)
                } else if hold.part + 1 < BITE.len() {
                    Passer::Held(self.passer_held(h, id, hold.part + 1))
                } else {
                    return self.passer_goes(h, id);
                }
            }
            Some(Passer::Leaving(ms)) if ms < GONE && hand::things(h).is_moving(id) => {
                Passer::Leaving(ms + dt)
            }
            Some(Passer::Leaving(_)) => {
                h.run(|r, _| r.gone[MAN] = true);
                self.story.originals.passer = None;
                return;
            }
            None => return,
        };
        self.story.originals.passer = Some(next);
    }

    /// The place where he can be spoken to moves along with him.
    fn follow_passer(&mut self, h: &Handle, id: i32) {
        let at = Movement::position(h, id);
        let Some(site) = self
            .sites
            .iter_mut()
            .find(|s| !s.used && s.kind == SiteKind::Prague(Visit::Vessel))
        else {
            return;
        };
        // At home he stands off the path, and the place lies in front of him.
        if self.campaign.journey.story.lesson && distance(site.at, at) > 1. {
            site.at = at;
            site.cell = self.map.locate(at).0;
            // Whoever clicks on him comes to him, from the side of the town.
            let before = [at[0], at[1] + ASIDE, at[2]];
            site.stand = Some(self.map.locate(before).1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::shots;
    use super::*;
    use vtm_game::rpg::conversation::reading::Reading;

    #[test]
    fn he_is_seized_first_and_let_go_last() {
        let clips: Vec<_> = BITE.iter().map(|p| p.drinks).collect();
        assert_eq!(clips.first(), Some(&"feed"));
        assert_eq!(clips.last(), Some(&"feedrelease"));
        assert!(clips[1..4].iter().all(|c| *c == "feeding"));
    }

    #[test]
    fn he_stands_in_front_with_his_back_to_christof() {
        let (christof, met) = ([460., -236., 8.], [456., -296., 9.]);
        let man = before(christof, met);
        // The same direction for both, so one of them sees the back of the other.
        assert!((moves::turn(man.yaw, moves::towards(christof, met))).abs() < 0.01);
        assert!((distance(christof, [man.at[0], man.at[1], 8.]) - CLOSE).abs() < 0.01);
        assert!(distance(man.at, met) < 1., "{man:?}");
    }

    #[test]
    fn the_camera_has_shots_for_a_deed_without_words() {
        let shots = shots::of(Cue::AfterFeed, "(he drinks)", &Reading::of(""));
        assert!(shots.len() > 1, "{shots:?}");
    }
}
