//! The second visit to Anezka's window. The quest is advanced by the
//! conversation after the dream, never by a camera cut or a skip.
use super::*;
use vtm_game::services::thing::Movement;

const END: u32 = 27_500;
const CUTS: [u32; 7] = [0, 8000, 11_000, 15_000, 16_000, 20_000, 21_500];
/// Each new picture of the nightmare comes with a beat of darkness.
const BEATS: [u32; 3] = [8000, 11_000, 15_000];
const BEAT: u32 = 500;

/// How dark the dream is, from 0 to 255: it opens from black, and blinks at every beat.
pub(in crate::gate) fn darkness(now: u32) -> u32 {
    let opening = 3000u32.saturating_sub(now) * 255 / 3000;
    let blink = |at: &u32| {
        let since = now.checked_sub(*at).filter(|t| *t < BEAT)?;
        Some((BEAT / 2 - since.abs_diff(BEAT / 2)) * 255 / (BEAT / 2))
    };
    opening.max(BEATS.iter().find_map(blink).unwrap_or(0))
}

fn cuts(old: u32, now: u32) -> impl Iterator<Item = u32> {
    CUTS.into_iter()
        .filter(move |&at| (at > old || old == 0) && at <= now)
}

fn camera(h: &Handle, name: &str, speed: f32) -> bool {
    let played = h
        .run(|r, i| {
            r.camera.play_path(
                path::load(&i.res, &i.fs, name.as_bytes()),
                speed,
                path::PathCaller {
                    instance: 0,
                    viewer: 0,
                },
            )
        })
        .unwrap_or(false);
    if !played {
        log::warn!("Missing window camera {name}. Continuing to the conversation.");
    } else {
        log::info!("Window scene: {name}");
    }
    played
}

fn pose(h: &Handle, id: i32, pos: Pos, angles: Pos) {
    Movement::set_position(h, id, pos);
    ThingRegistry::set_orientation(h, id, angles);
}

fn motion(h: &Handle, id: i32, key: i32, speed: f32) {
    Animation::stop_action(h, id);
    Animation::play_script_motion(h, id, key, false, speed);
}

impl Gate {
    pub(super) fn missing_window(&mut self, h: &Handle, dt: u32, skip: bool) -> bool {
        let old = self.story.window_ms;
        let now = old.saturating_add(dt.max(1)).min(END);
        // The level's cast member owns three authored marks, including
        // the search position across the courtyard. Never move a saved unit.
        let Some(anezka) = h
            .run(|r, _| {
                let key = r.world.things.iter().enumerate().find_map(|(k, t)| {
                    (t.tmpl.eq_ignore_ascii_case("anezka") && r.sim.things.get(k)?.track.len() >= 3)
                        .then_some(k)
                })?;
                Some(r.guid(key))
            })
            .flatten()
        else {
            log::warn!("Missing Anezka's window marks. Continuing with dialogue.");
            self.story.window_ms = 0;
            return true;
        };
        let hero = self
            .units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
            .unwrap_or_else(|| self.hero())
            .id;
        let start = Movement::frame(h, anezka, 0);
        let search = Movement::frame(h, anezka, 1);
        let meeting = Movement::frame(h, anezka, 2);
        if !skip && now < END {
            for cut in cuts(old, now) {
                if BEATS.contains(&cut) {
                    let at = Movement::position(h, anezka);
                    self.opening_sound("blood_drain_fast_lp", at, 0.26);
                }
                let ok = match cut {
                    0 => {
                        self.stop(h);
                        if let Some(place) = PartyPlaces::place_records(h, PlaceTable::Conversation)
                            .and_then(|places| {
                                places.iter().position(|p| p.key == 0 && p.order == 0)
                            })
                        {
                            PartyPlaces::place_member(h, hero, PlaceTable::Conversation, place);
                        }
                        motion(h, hero, 185, 30.);
                        camera(h, "ANZKChrisDreams.ncp", 15.)
                    }
                    8000 => {
                        Animation::stop_action(h, hero);
                        pose(h, anezka, start.position, start.angles);
                        Self::cast_motion(h, anezka, "run", true);
                        self.opening_sound("thunder_01", start.position, 0.4);
                        camera(h, "Nightmare.ncp", 190.)
                    }
                    11_000 => {
                        pose(h, anezka, meeting.position, meeting.angles);
                        Self::cast_motion(h, anezka, "stand", true);
                        motion(h, anezka, 140, 15.);
                        self.opening_sound("Anezka_Breath_4", meeting.position, 0.56);
                        camera(h, "AnezkaRunning.ncp", 15.)
                    }
                    15_000 => {
                        let mut beside = meeting.position;
                        beside[0] -= 60.;
                        pose(h, hero, meeting.position, meeting.angles);
                        pose(h, anezka, beside, meeting.angles);
                        motion(h, hero, 119, 30.);
                        motion(h, anezka, 120, 30.);
                        self.opening_sound("Anezka_Scream_10", beside, 0.6);
                        camera(h, "ChrisRevealed.ncp", 22.)
                    }
                    16_000 => {
                        motion(h, hero, 128, 30.);
                        motion(h, anezka, 129, 30.);
                        true
                    }
                    20_000 => {
                        self.opening_sound("whoosh_pickup", meeting.position, 0.34);
                        true
                    }
                    21_500 => {
                        pose(h, hero, search.position, search.angles);
                        motion(h, hero, 141, 30.);
                        camera(h, "ChrisSearch.ncp", 30.)
                    }
                    _ => unreachable!(),
                };
                if !ok {
                    return self.missing_window(h, 0, true);
                }
            }
            if (8000..11_000).contains(&now) {
                let step = (now - 8000) as f32 * 0.21;
                let fraction = (step / distance(start.position, meeting.position).max(1.)).min(1.);
                Movement::set_position(
                    h,
                    anezka,
                    nav::mix(start.position, meeting.position, fraction),
                );
            }
            self.story.window_ms = now;
            return false;
        }
        // Both exit paths leave the speaker on the same mark. After the whole dream they
        // are still searching, and the last picture stays for the one line that follows.
        self.story.window_ms = 0;
        Self::cast_motion(h, anezka, "stand", true);
        if !skip {
            self.story.track = Some("ChrisSearch.ncp".into());
            return true;
        }
        Animation::stop_action(h, hero);
        pose(h, hero, search.position, search.angles);
        self.release_shot(h);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_dream_blinks_and_never_stays_dark() {
        assert_eq!(darkness(0), 255);
        assert_eq!(darkness(5000), 0);
        for at in BEATS {
            assert_eq!(darkness(at + BEAT / 2), 255);
            assert_eq!(darkness(at + BEAT), 0);
        }
        assert_eq!(darkness(END), 0);
    }
    #[test]
    fn a_slow_frame_never_drops_or_repeats_a_window_cut() {
        for dt in [1, 16, 333, 1000, 8200, END] {
            let seen: Vec<_> = (0..END)
                .step_by(dt as usize)
                .flat_map(|at| cuts(at, at + dt))
                .collect();
            assert_eq!(seen, CUTS);
        }
    }
}
