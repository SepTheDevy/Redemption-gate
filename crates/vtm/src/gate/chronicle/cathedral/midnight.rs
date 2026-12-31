//! UTWN_40_1_OutsideCathedral. Its clock counts down once, even if a
//! frame straddles several timers. Only the handoff transfers the party.
use super::*;
use vtm_game::services::thing::{Animation, Movement};

const CUTS: [u32; 12] = [
    3100, 6100, 9100, 13_100, 14_400, 15_700, 17_000, 22_000, 25_000, 26_000, 28_000, 32_000,
];
const END: u32 = 36_000;

fn cuts(old: u32, now: u32) -> impl Iterator<Item = u32> {
    CUTS.into_iter().filter(move |&cut| old < cut && cut <= now)
}

fn hands(h: &Handle, index: i32, forward: bool) {
    // The exported frames carry the pivot and relative turn of each hand.
    for key in [138, 139] {
        if let Some(id) = h.run(|r, _| r.guid(key))
            && Movement::num_frames(h, id) > index
        {
            let frame = Movement::frame(h, id, index);
            let angles = if forward {
                frame.angles
            } else {
                frame.angles.map(|a| -a)
            };
            Movement::rotate_about(h, id, index, frame.position, angles, 1.);
        }
    }
}

fn motion(h: &Handle, key: usize, code: i32) {
    if let Some(id) = h.run(|r, _| r.guid(key)) {
        Animation::stop_action(h, id);
        Animation::play_script_motion(h, id, code, false, 30.);
    }
}

impl Gate {
    pub(super) fn midnight_start(&mut self, h: &Handle) {
        self.stop(h);
        self.story.cathedral_ms = 1;
        hands(h, 3, true);
        Self::story_path(h, b"UTWNOutside1.ncp", None);
    }

    pub(in crate::gate) fn midnight_fade(&self) -> Option<u32> {
        (self.campaign.journey.room == P(94) && self.story.cathedral_ms > 0)
            .then(|| self.story.cathedral_ms.saturating_sub(32_000).min(4000) * 255 / 4000)
    }

    pub(super) fn midnight_tick(&mut self, h: &Handle, dt: u32, skip: bool) {
        let last = self.story.cathedral_ms;
        let now = last.saturating_add(dt.max(1));
        if !skip && now < END {
            for cut in cuts(last, now) {
                self.midnight_cut(h, cut);
            }
            self.story.cathedral_ms = now;
            return;
        }
        self.story.cathedral_ms = 0;
        self.release_shot(h);
        let mut next = self.snapshot().enter(P(106), 0);
        next.journey.story.cathedral.midnight = true;
        self.reload = Some(next);
    }

    // The countdown is a broadcast, not a local combat sound. Keep it
    // audible from the clock tower and from inside the cathedral alike.
    fn midnight_cut(&mut self, h: &Handle, cut: u32) {
        let ear = self.hero().at;
        match cut {
            3100 => {
                motion(h, 137, 142);
                Self::story_path(h, b"UTWNExtCathedral.ncp", None);
            }
            6100 => {
                hands(h, 2, false);
                self.opening_sound("countdown_clockTick", ear, 0.38);
                Self::story_path(h, b"UTWNClock2.ncp", None);
                self.story.play(h, b"crowd_timesSquare_amb.mp3", None, true);
            }
            9100 => {
                self.story.silence(h);
                Self::story_path(h, b"GetUpVuk.ncp", Some(4880));
                self.story.play(h, b"amb_heartbeat.mp3", None, true);
            }
            13_100 => {
                self.story.silence(h);
                Self::story_path(h, b"UTWNClock3.ncp", None);
                self.story.play(h, b"crowd_timesSquare_amb.mp3", None, true);
                self.opening_sound("finalCountdown_three", ear, 0.54);
            }
            14_400 => self.opening_sound("finalCountdown_two", ear, 0.54),
            15_700 => self.opening_sound("finalCountdown_one", ear, 0.54),
            17_000 => {
                hands(h, 2, false);
                self.opening_sound("bell_toll_01_lp", ear, 0.28);
                self.opening_sound("countdown_clockTick", ear, 0.30);
                self.opening_sound("finalCountdown_HNY", ear, 0.54);
            }
            22_000 => {
                self.story.silence(h);
                Self::story_path(h, b"UTWNOutside2.ncp", None);
            }
            25_000 => {
                Self::story_path(h, b"VukHand.ncp", None);
                motion(h, 149, 122);
                self.opening_sound("vukodlak_airBlast", ear, 0.36);
                self.story.play(h, b"amb_heartbeat.mp3", None, true);
            }
            26_000 => self.opening_sound("vukodlak_lidSmash", ear, 0.38),
            28_000 => {
                motion(h, 137, 141);
                self.opening_sound("vukodlak_awakens", ear, 0.52);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn countdown_does_not_repeat_or_lose_a_tick_at_a_boundary() {
        let mut seen = Vec::new();
        let mut last = 1;
        for now in [3070, 3100, 6100, 13_099, 15_700, 17_000, 27_150, END] {
            seen.extend(cuts(last, now));
            last = now;
        }
        assert_eq!(seen, CUTS);
    }
}
