//! Location introductions in the Prague scripts. These are transient render
//! state. The destination room, quest and dialogue own progression and saves.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Before {
    ClockTower,
    StThomas,
    Embrace,
    Water,
}

impl Before {
    // The two OLDT_7_1 views each fade in over three seconds, hold for two,
    // then fade out over three. OLDT_7_4 has a 895-unit track at 150 units/s.
    // In HAVN_7_4 the opening words begin two seconds into AwakenWater.
    fn shot(self) -> (&'static str, f32, u32) {
        match self {
            Self::ClockTower => ("ClockTowerByNight.ncp", 30., 8_000),
            Self::StThomas => ("StThomasByNight.ncp", 30., 8_000),
            Self::Embrace => ("Embrace.ncp", 150., 5_969),
            Self::Water => ("AwakenWater.ncp", 15., 2_000),
        }
    }

    fn next(self) -> Option<Self> {
        (self == Self::ClockTower).then_some(Self::StThomas)
    }

    fn fade(self, elapsed: u32) -> u32 {
        let remain = self.shot().2.saturating_sub(elapsed);
        let ramp = |ms: u32, length: u32| length.saturating_sub(ms) * 255 / length;
        match self {
            Self::ClockTower | Self::StThomas => ramp(elapsed.min(remain), 3000),
            Self::Embrace | Self::Water => ramp(elapsed, 1000),
        }
    }
}

impl Stage {
    pub(in crate::gate) fn in_shot(&self) -> bool {
        self.before.is_some() || self.window_ms > 0 || self.queued == Some(Cue::MissingWindow)
    }

    pub(in crate::gate) fn shot_fade(&self) -> Option<u32> {
        self.before.map(|shot| shot.fade(self.shot_ms))
    }

    pub(in crate::gate) fn shot_sample(&self) -> Option<&'static str> {
        if let Some(track) = self.track {
            return Some(track.trim_end_matches(".ncp"));
        }
        let shot = self.before?;
        let (file, _, duration) = shot.shot();
        (self.shot_ms >= duration / 2).then(|| file.trim_end_matches(".ncp"))
    }
}

pub(super) fn camera(h: &Handle, name: &str, speed: f32) -> bool {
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
    if played {
        log::info!("Story camera {name}");
    } else {
        log::warn!("Unavailable story camera {name}. Continuing the scene.");
    }
    played
}

impl Gate {
    pub(super) fn play_before(&mut self, h: &Handle, dt: u32, skip: bool) -> bool {
        let Some(shot) = self.story.before else {
            return false;
        };
        let (name, speed, duration) = shot.shot();
        let elapsed = self.story.shot_ms;
        let now = elapsed.saturating_add(dt.max(1));
        if elapsed == 0 {
            self.stop(h);
            if shot == Before::Water {
                self.awaken_pose(h);
            }
        }
        if !skip && now < duration && (elapsed > 0 || camera(h, name, speed)) {
            self.story.shot_ms = now;
        } else {
            self.story.before = shot.next();
            self.story.shot_ms = 0;
            // Keep the water pan across the first line only when we actually
            // played it. Skipping and a missing track use the regular close-up.
            self.story.water_continues = shot == Before::Water && !skip && elapsed > 0;
            if !self.story.water_continues {
                self.release_shot(h);
            }
        }
        // Consume this frame, including a skip on the exact boundary.
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::ui::check::stage::{Fill, scene};

    #[test]
    fn one_press_at_a_cut_never_skips_the_next_scene() {
        let (mut game, handle) = scene(Fill::Plain);
        let original = game.campaign.clone();
        game.story.before = Some(Before::ClockTower);
        game.story.queued = Some(Cue::Raid);
        game.story.shot_ms = 7980;
        game.scene_tick(&handle, 20, Some(Action::Skip));
        assert_eq!(game.story.before, Some(Before::StThomas));
        assert_eq!(game.story.shot_ms, 0);
        assert_eq!(game.story.queued, Some(Cue::Raid));
        assert!(game.story.busy());
        game.scene_tick(&handle, 20, Some(Action::Skip));
        assert_eq!(game.story.before, None);
        assert_eq!(game.story.queued, Some(Cue::Raid));
        assert!(!game.story.in_shot());
        assert_eq!(game.campaign, original);
    }

    #[test]
    fn a_late_frame_consumes_only_the_pan_and_keeps_the_awakening() {
        let (mut game, handle) = scene(Fill::Plain);
        game.story.before = Some(Before::Water);
        game.story.queued = Some(Cue::Awaken);
        game.story.shot_ms = 1200;
        game.scene_tick(&handle, 10_000, None);
        assert!(game.story.before.is_none());
        assert!(game.story.water_continues);
        assert_eq!(game.story.queued, Some(Cue::Awaken));
        assert!(game.story.talk.is_none());
    }

    #[test]
    fn sunset_returns_control_after_two_distinct_cuts() {
        let mut shot = Some(Before::ClockTower);
        let mut cuts = Vec::new();
        while let Some(current) = shot {
            cuts.push(current.shot().0);
            let duration = current.shot().2;
            assert_eq!(current.fade(0), 255);
            assert_eq!(current.fade(duration / 2), 0);
            assert_eq!(current.fade(duration), 255);
            shot = current.next();
        }
        assert_eq!(cuts, ["ClockTowerByNight.ncp", "StThomasByNight.ncp"]);
        assert!(Before::Water.next().is_none());
        assert!(Before::Embrace.next().is_none());
    }
}
