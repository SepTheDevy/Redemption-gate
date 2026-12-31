//! Location introductions in the Prague scripts. These are transient render
//! state. The destination room, quest and dialogue own progression and saves.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Before {
    ClockTower,
    StThomas,
    Embrace,
    /// The Green Frog, on the first visit.
    Frog,
    /// Count Orsi's reception, on arrival.
    Party,
    /// The Haus de Hexe from its gate.
    Hexe,
    /// The great gear of the clock, out of the burning dawn.
    Gear,
    /// The freighter at sea.
    Ship,
    /// Anezka in the hold, before the nightmare.
    Hold,
}

/// What an introduction plays while the camera moves. (ms, sound, gain)
const HORNS: [(u32, &str, f32); 2] = [
    (3_000, "harbor_horn_02", 0.3),
    (14_000, "harbor_horn_02", 0.3),
];
const WAKE: [(u32, &str, f32); 2] = [
    (6_070, "whoosh_pickup", 0.4),
    (6_800, "Christof_Scream_7", 0.5),
];

impl Before {
    // The two OLDT_7_1 views each fade in over three seconds, hold for two,
    // then fade out over three. OLDT_7_4 has a 895-unit track at 150 units/s.

    fn shot(self) -> (&'static str, f32, u32) {
        match self {
            Self::ClockTower => ("ClockTowerByNight.ncp", 30., 8_000),
            Self::StThomas => ("StThomasByNight.ncp", 30., 8_000),
            Self::Embrace => ("Embrace.ncp", 150., 5_969),

            Self::Frog => ("FrogIntro.ncp", 40., 11_350),
            Self::Party => ("V1_OrsiParty.ncp", 100., 16_100),
            Self::Hexe => ("V1_HausLook.ncp", 150., 9_250),
            Self::Gear => ("gearMove.ncp", 60., 21_000),
            Self::Ship => ("CARGPanShip.ncp", 40., 18_000),
            // The track ends at 6070. A white flash covers the cut to the dream.
            Self::Hold => ("cargPanAnezka.ncp", 60., 7_070),
        }
    }

    fn next(self) -> Option<Self> {
        match self {
            Self::ClockTower => Some(Self::StThomas),
            Self::Ship => Some(Self::Hold),
            _ => None,
        }
    }

    /// The view the scripts show before the words of `cue`.
    fn ahead(cue: Cue) -> Option<Self> {
        match cue {
            Cue::HausLook => Some(Self::Hexe),
            Cue::Nightmare => Some(Self::Ship),
            _ => None,
        }
    }

    /// The bit that remembers an arrival shown once in a campaign.
    fn once(self) -> u8 {
        match self {
            Self::Frog => 1,
            Self::Party => 2,
            _ => 0,
        }
    }

    fn sounds(self) -> &'static [(u32, &'static str, f32)] {
        match self {
            Self::Ship => &HORNS,
            Self::Hold => &WAKE,
            // Both come with the fade to black.
            Self::ClockTower => &[(5_000, "bell_toll_01_lp", 1.)],
            Self::StThomas => &[(5_000, "crow_shortCaw", 1.)],
            _ => &[],
        }
    }

    /// The colour the picture comes out of or goes into.
    fn ink(self, elapsed: u32) -> u32 {
        match self {
            Self::Gear => 0xffffff,
            // The hold comes out of the dark and ends in the flash.
            Self::Hold if elapsed >= 4_000 => 0xffffff,
            _ => 0,
        }
    }

    fn fade(self, elapsed: u32) -> u32 {
        let remain = self.shot().2.saturating_sub(elapsed);
        let ramp = |ms: u32, length: u32| length.saturating_sub(ms) * 255 / length;
        match self {
            Self::ClockTower | Self::StThomas => ramp(elapsed.min(remain), 3000),
            Self::Embrace => ramp(elapsed, 1000),
            Self::Frog | Self::Party => ramp(elapsed, 600),
            Self::Hexe => 0,
            Self::Gear => ramp(elapsed, 8000),
            Self::Ship => ramp(elapsed, 1000).max(ramp(remain, 3000)),
            // The flash falls away over the last second.
            Self::Hold if elapsed < 4_000 => ramp(elapsed.saturating_sub(1_000), 3_000),
            Self::Hold if elapsed < 6_070 => 0,
            Self::Hold => (remain * 255 / 1000).min(255),
        }
    }

    /// How much of which colour lies over the picture. Gentle flashes are weaker. The long one before the
    /// gears would look like smoke then, so that view comes out of the dark.
    fn cover(self, elapsed: u32, gentle: bool) -> (u32, u32) {
        let (fade, ink) = (self.fade(elapsed), self.ink(elapsed));
        match self {
            Self::Gear if gentle => (self.fade(elapsed * 4), 0),
            _ if gentle && ink != 0 => (fade * 96 / 255, ink),
            _ => (fade, ink),
        }
    }
}

impl Stage {
    pub(in crate::gate) fn in_shot(&self) -> bool {
        self.before.is_some() || self.window_ms > 0 || self.queued == Some(Cue::MissingWindow)
    }

    /// The colour over the picture of a view that has one before its scene.
    pub(in crate::gate) fn shot_fade(&self, gentle: bool) -> Option<(u32, u32)> {
        self.before.map(|shot| shot.cover(self.shot_ms, gentle))
    }

    /// Play the view that belongs before `cue`, when it has one.
    pub(in crate::gate) fn introduce(&mut self, cue: Cue) {
        if let Some(shot) = Before::ahead(cue) {
            self.before = Some(shot);
            self.shot_ms = 0;
        }
    }

    pub(in crate::gate) fn shot_sample(&self) -> Option<&str> {
        if let Some(track) = &self.track {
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

/// The view a room opens on, from where the campaign stands.
pub(super) fn opening(c: &Campaign, queued: Option<Cue>) -> Option<Before> {
    let vienna = &c.journey.story.vienna;
    let shot = match (c.journey.room, queued) {
        (LastWalk, _) if c.at.is_none() => Before::Embrace,

        (Place(92), Some(cue)) => return Before::ahead(cue),
        (Place(48), _) if c.at.is_none() && !vienna.invited => Before::Frog,
        (Place(54), _) if c.at.is_none() && !vienna.met => Before::Party,
        _ => return None,
    };
    (vienna.intros & shot.once() == 0).then_some(shot)
}

impl Gate {
    /// Leaves an arrival to the script of the room, which knows who does what in it.
    fn receive(&mut self, h: &Handle, shot: Before) -> bool {
        let class = match shot {
            Before::Frog => "FROG_20_3",
            Before::Party => "ORSI_20_5_MeetOrsi",
            _ => return false,
        };
        let shown = self.room_receives(h, class);
        if shown {
            h.camera_do(|c| c.add_fade(0., 255., 0.6, false));
        }
        shown
    }

    pub(super) fn play_before(&mut self, h: &Handle, dt: u32, skip: bool) -> bool {
        let Some(shot) = self.story.before else {
            return false;
        };
        let (name, speed, duration) = shot.shot();
        let elapsed = self.story.shot_ms;
        let now = elapsed.saturating_add(dt.max(1));
        if elapsed == 0 {
            self.stop(h);
            let shown = !skip && self.receive(h, shot);
            self.campaign.journey.story.vienna.intros |= shot.once();
            if shown {
                self.story.before = None;
                return true;
            }
            if shot == Before::Hold {
                h.run(|r, _| r.gone[2] = false);
            }
        }
        if shot == Before::Gear {
            self.turn_gear(h, dt);
        }
        if shot == Before::Hold && !skip {
            self.pulse(dt);
        }
        if shot == Before::Embrace {
            self.walk_home(h, elapsed, now, dt);
        }
        if !skip {
            let ear = self.hero().at;
            for (at, sound, gain) in shot.sounds() {
                if elapsed < *at && *at <= now {
                    self.opening_sound(sound, ear, *gain);
                }
            }
        }
        if !skip && now < duration && (elapsed > 0 || camera(h, name, speed)) {
            self.story.shot_ms = now;
        } else {
            self.story.before = shot.next();
            self.story.shot_ms = 0;
            self.release_shot(h);
            if shot == Before::StThomas && !skip {
                self.story.fade_in(3_000);
            }
            if shot == Before::Gear {
                self.message("Sunrise   /   The clock has sealed the roof.");
            }
        }
        // Consume this frame, including a skip on the exact boundary.
        true
    }
}

impl Stage {
    /// The picture comes out of the dark within this time.
    pub(super) fn fade_in(&mut self, ms: u32) {
        self.originals.dark = (ms, ms);
    }

    /// The black a place has begun with and that has not lifted yet.
    pub(in crate::gate) fn dark(&self) -> Option<u32> {
        let (left, whole) = self.originals.dark;
        let dark = left * 255 / whole.max(1);
        (dark > 0).then_some(dark << 24)
    }

    /// The black that still lies over the world when a view or a scene has given it back.
    pub(in crate::gate) fn veil(&self) -> Option<u32> {
        self.dark().max(self.lens.veil())
    }
}

/// Christof sets out for the old town a second into the view of the rain.
const SETS_OUT: u32 = 1_000;

impl Gate {
    /// The last mortal walk begins by itself. It goes on when the picture is the player's again.
    fn walk_home(&mut self, h: &Handle, before: u32, now: u32, dt: u32) {
        if before < SETS_OUT && now >= SETS_OUT {
            let goal = SiteKind::Prague(prague::Visit::Threshold);
            if let Some(i) = self.sites.iter().position(|s| s.kind == goal) {
                self.walk_to(h, HERO, self.sites[i].at, Goal::Site(i));
            }
        }
        if self.walk.is_some() {
            self.walk_tick(h, dt);
        }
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
    fn a_late_frame_consumes_only_the_pan_and_keeps_the_raid() {
        let (mut game, handle) = scene(Fill::Plain);
        game.story.before = Some(Before::StThomas);
        game.story.queued = Some(Cue::Raid);
        game.story.shot_ms = 1200;
        game.scene_tick(&handle, 10_000, None);
        assert!(game.story.before.is_none());
        // Whoever watches to the end sees the street come out of the dark.
        assert_eq!(game.story.veil(), Some(255 << 24));
        game.script_timers(&handle, 3_000);
        assert_eq!(game.story.originals.dark.0, 0);
        assert_eq!(game.story.queued, Some(Cue::Raid));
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

        assert!(Before::Embrace.next().is_none());
    }

    #[test]
    fn the_crossing_shows_the_ship_then_anezka_and_then_the_nightmare() {
        let (mut game, handle) = scene(Fill::Plain);
        game.story.queued = Some(Cue::Nightmare);
        game.story.introduce(Cue::Nightmare);
        assert_eq!(game.story.before, Some(Before::Ship));
        // It opens out of black and goes back to black.
        assert_eq!(Before::Ship.fade(0), 255);
        assert_eq!(Before::Ship.fade(9_000), 0);
        assert_eq!(Before::Ship.fade(18_000), 255);
        game.scene_tick(&handle, 20, Some(Action::Skip));
        assert_eq!(game.story.before, Some(Before::Hold));
        assert_eq!(game.story.queued, Some(Cue::Nightmare));
        game.scene_tick(&handle, 20, Some(Action::Skip));
        assert_eq!(game.story.before, None);
        assert_eq!(game.story.queued, Some(Cue::Nightmare));
    }

    #[test]
    fn the_dawn_and_the_dream_fall_out_of_white() {
        assert_eq!((Before::Gear.fade(0), Before::Gear.ink(0)), (255, 0xffffff));
        assert_eq!(Before::Gear.fade(8_000), 0);
        assert_eq!((Before::Hold.fade(0), Before::Hold.ink(0)), (255, 0));
        assert_eq!(Before::Hold.fade(4_000), 0);
        assert_eq!(Before::Gear.fade(21_000), 0);
        assert_eq!(Before::Hold.fade(6_069), 0);
        assert_eq!(Before::Hold.ink(6_069), 0xffffff);
        assert_eq!(Before::Hold.fade(6_070), 255);
        assert_eq!(Before::Hold.fade(7_070), 0);
        // Gentle flashes: no grey haze for eight seconds, and a weaker white at the end of the hold.
        assert_eq!(Before::Gear.cover(0, true), (255, 0));
        assert_eq!(Before::Gear.cover(2_000, true), (0, 0));
        assert_eq!(Before::Gear.cover(4_000, false), (127, 0xffffff));
        assert_eq!(Before::Hold.cover(6_070, true), (96, 0xffffff));
        assert_eq!(Before::Hold.cover(6_070, false), (255, 0xffffff));
        assert_eq!(Before::Hold.cover(0, true), (255, 0));
        for shot in [Before::Ship, Before::ClockTower, Before::Embrace] {
            assert_eq!(shot.ink(0), 0);
        }
    }

    #[test]
    fn an_arrival_in_vienna_is_shown_once() {
        let mut c = Campaign::default();
        c.at = None;
        for (room, shot) in [(48, Before::Frog), (54, Before::Party)] {
            c.journey.room = Place(room);
            assert_eq!(opening(&c, None), Some(shot));
            // Not over a save made inside, and not on a second visit.
            c.at = Some([0.; 3]);
            assert_eq!(opening(&c, None), None);
            c.at = None;
            c.journey.story.vienna.intros |= shot.once();
            assert_eq!(opening(&c, None), None);
        }
        c.journey.story.vienna = Default::default();
        c.journey.story.vienna.invited = true;
        c.journey.room = Place(48);
        assert_eq!(opening(&c, None), None);
        // A save between the two halves of the crossing resumes with the ship.
        c.journey.room = Place(92);
        assert_eq!(opening(&c, Some(Cue::Nightmare)), Some(Before::Ship));
        assert_eq!(opening(&c, Some(Cue::LilyIdent)), None);
    }

    #[test]
    fn a_skipped_arrival_is_remembered_and_older_saves_have_seen_none() {
        let (mut game, handle) = scene(Fill::Plain);
        game.story.before = Some(Before::Frog);
        game.scene_tick(&handle, 20, Some(Action::Skip));
        assert_eq!(game.story.before, None);
        assert_eq!(game.campaign.journey.story.vienna.intros, 1);
        let mut old = Campaign::default().journey.story.vienna;
        let text = serde_json::to_string(&old).unwrap();
        assert!(!text.contains("intros"));
        old = serde_json::from_str("{}").unwrap();
        assert_eq!(old.intros, 0);
    }
}
