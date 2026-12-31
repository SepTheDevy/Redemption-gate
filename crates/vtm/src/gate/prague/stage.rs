//! Play the opening and conversations inside the existing tactical session.
//! A scene owns its camera and voice only while it is on screen.
use super::dialogue::{self, Cue, Talk};
use super::intro::{Film, Intro};
mod acting;
mod angles;
mod callers;
mod choreography;
mod facelight;
mod lens;
mod original;
mod presence;
pub(in crate::gate) use original::answers::{CLICKED, MORNING, Then};
mod reel;
mod shots;
mod window;
#[cfg(test)]
pub(super) fn check_cameras(
    install: &Install,
    cue: Cue,
    conversation: &vtm_formats::conv::Conversation,
    seen: &mut std::collections::BTreeSet<&'static str>,
) {
    for (event, part) in conversation.events.iter().enumerate() {
        for (index, _) in part.nodes.iter().enumerate() {
            if let Some((name, speed)) = angles::track(cue, event, index)
                && seen.insert(name)
            {
                assert!(speed.is_finite() && speed > 0.);
                let path = path::load(&install.res, &install.fs, name.as_bytes())
                    .unwrap_or_else(|e| panic!("{cue:?} {name}: {e}"));
                assert!(!path.keys.is_empty());
                for t in [0., path.end_time * 0.5, path.end_time] {
                    let (p, a, _) = path::pose_at(&path, t);
                    assert!(
                        p.into_iter()
                            .chain([a.pitch, a.roll, a.yaw])
                            .all(f32::is_finite),
                        "{cue:?}: non-finite camera {name} at {t}"
                    );
                }
            }
        }
    }
}
use super::*;
use reel::Before;
use std::path::Path;
use std::rc::Rc;
use vtm_formats::voice::VoiceTables;
use vtm_game::{
    camera::{ThingId, director::Beat, path},
    rpg::conversation::ConvSound,
    services::{
        misc::{PartyPlaces, PlaceTable},
        thing::{Animation, ThingRegistry},
    },
};
use vtm_script::natives::misc::{PlaceKey, find_place};
pub(super) use window::darkness as dream_darkness;

// Return control before the retail animation would collect the sword for us.
const RISE_MS: u32 = 7600;

/// The original shot has one key. Ease back and rise with Christof so he
/// stays in the frame past the seated pose on a widescreen display.
fn follow_rise(path: &mut vtm_formats::world::ncp::Path) {
    let [start] = path.keys.as_slice() else {
        return;
    };
    let mut start = *start;
    start.stale = false;
    start.position_coeffs = [[0.; 3]; 3];
    start.angle_coeffs = [[0.; 3]; 3];
    start.inv_length = 1. / 4300.;
    let rise = [22., -17., 34.];
    let mut move_up = start;
    move_up.time = 4300.;
    move_up.inv_length = 1. / 2700.;
    move_up.position_coeffs = [[0.; 3], rise.map(|v| 3. * v), rise.map(|v| -2. * v)];
    let mut end = start;
    end.time = 7000.;
    end.inv_length = 1. / (RISE_MS as f32 - end.time);
    end.position = std::array::from_fn(|i| start.position[i] + rise[i]);
    let mut hold = end;
    hold.time = RISE_MS as f32;
    hold.stale = true;
    path.end_time = hold.time;
    path.keys = vec![start, move_up, end, hold];
}

/// The two at the gate of Orsi's factory.
const FACTORY_GUARDS: [usize; 2] = [147, 149];

/// Both guards have the same name in the script. The second one repeats what the first has said.
/// While they wait for the painting they talk to each other.
fn at_the_factory(cue: Cue, node: usize, said: (usize, usize)) -> (usize, usize) {
    let [first, second] = FACTORY_GUARDS;
    let (who, other) = if node.is_multiple_of(2) {
        (first, second)
    } else {
        (second, first)
    };
    match cue {
        Cue::WherePainting => (who, other),
        Cue::NoInvite | Cue::EnterFactory => (who, said.1),
        _ => said,
    }
}

#[derive(Default)]
pub(in crate::gate) struct Stage {
    pub(in crate::gate) new_story: bool,
    pub(in crate::gate) mine_exit: Option<usize>,
    pub(in crate::gate) film: Option<Intro>,
    pub(in crate::gate) elapsed: u32,
    pub(in crate::gate) alarm_ms: u32,
    pub(in crate::gate) threshold_ms: u32,
    pub(in crate::gate) seal_ms: u32,
    posed: bool,
    pub(in crate::gate) gear_ms: u32,

    pub(in crate::gate) window_ms: u32,
    before: Option<Before>,
    shot_ms: u32,
    water_continues: bool,

    scene_prop: Option<i32>,
    track: Option<Rc<str>>,
    pub(in crate::gate) lens: lens::Lens,
    pub(in crate::gate) players: acting::Players,
    pub(in crate::gate) acts: acting::Play,
    pub(in crate::gate) change_ms: u32,
    pub(in crate::gate) castle_ms: u32,
    pub(in crate::gate) ship_ms: u32,
    pub(in crate::gate) skiff_ms: u32,
    pub(in crate::gate) lift_ms: u32,
    pub(in crate::gate) cathedral_ms: u32,
    pub(in crate::gate) memory: usize,
    pub(in crate::gate) credits: Vec<(bool, String)>,
    pub(in crate::gate) bounce: Option<Pos>,
    pub(in crate::gate) road: Option<(u32, Box<Campaign>)>,
    pub(in crate::gate) hazard: Option<usize>,
    pub(in crate::gate) view: u8,
    pub(in crate::gate) talk: Option<Talk>,
    pub(in crate::gate) shop: Option<Visit>,
    pub(in crate::gate) market_ammo: bool,
    pub(in crate::gate) opener: Option<(usize, Attack)>,
    pub(in crate::gate) queued: Option<Cue>,
    pub(in crate::gate) voices: Option<VoiceTables>,
    pub(in crate::gate) voice: Option<u32>,
    /// The person the running voice belongs to.
    pub(in crate::gate) heard: Option<usize>,
    sheet: Option<i32>,
    levels: Option<(f32, f32)>,
    /// Pink has fed and wants to talk about it.
    pink_drank: bool,
    pub(in crate::gate) originals: original::Originals,
}
impl Stage {
    pub(in crate::gate) fn credit_duration(&self) -> u32 {
        (self.credits.len() as u32 + 18) * 480
    }
    pub(in crate::gate) fn enter_daylight(&mut self, h: &Handle, dt: u32) {
        if self.threshold_ms == 0 {
            return;
        }
        if self.busy() {
            self.threshold_ms = 0;
            return;
        }
        self.threshold_ms = self.threshold_ms.saturating_sub(dt);
        let x = 1. - self.threshold_ms as f32 / 900.;
        self.level(h, 0.25 + 0.75 * x * x * (3. - 2. * x));
    }
    pub(in crate::gate) fn busy(&self) -> bool {
        self.film.is_some()
            || !self.credits.is_empty()
            || self.view != 0
            || self.change_ms > 0
            || self.before.is_some()
            || self.castle_ms > 0
            || self.ship_ms > 0
            || self.lift_ms > 0
            || self.cathedral_ms > 0
            || self.skiff_ms > 0
            || self.road.is_some()
            || self.talk.is_some()
            || self.originals.closing.is_some()
            || self.originals.beat.is_some()
            || self.shop.is_some()
            || self.queued.is_some()
    }
    pub(in crate::gate) fn silence(&mut self, h: &Handle) {
        if let Some(id) = self.voice.take() {
            ConvSound::stop(h, id);
        }
    }
    fn level(&mut self, h: &Handle, gain: f32) {
        if let Some(sound) = h.0.sound.borrow().as_ref() {
            let mut snd = sound.borrow_mut();
            let (m, a) = *self
                .levels
                .get_or_insert_with(|| (snd.music_level(), snd.ambient_level()));
            snd.set_music_level(m * gain);
            snd.set_ambient_level(a * gain);
            if gain == 1. {
                self.levels = None;
            }
        }
    }
    pub(in crate::gate) fn play(
        &mut self,
        h: &Handle,
        name: &[u8],
        guid: Option<i32>,
        quiet: bool,
    ) -> Option<u32> {
        let clip = ConvSound::load(h, name)?;
        self.voice = Some(clip.id);
        self.heard = None;
        ConvSound::play(
            h,
            clip.id,
            if quiet {
                0.56
            } else if guid.is_some() {
                0.78
            } else {
                0.72
            },
        );
        if let Some(g) = guid {
            ConvSound::start_lip_sync(h, g, clip.id);
        }
        Some(clip.length_ms.min(180_000) as u32)
    }
}

impl Gate {
    pub(crate) fn playing_intro(&self) -> bool {
        !self.startup && self.story.film.is_some()
    }

    pub(in crate::gate) fn cinematic(&self) -> bool {
        !self.startup && self.story.busy()
    }

    pub(in crate::gate) fn begin_scene(
        &mut self,
        root: &Path,
        beginning: bool,
    ) -> Result<(), String> {
        story::goals::begin(&mut self.campaign);
        let final_cue = self.campaign.cathedral_outcome();
        let c = &self.campaign;
        if c.city() {
            // Incidental doors, drops and containers must never substitute for
            // a required actor or exit, nor invalidate an otherwise good map.
            for (entry, _, _) in c.journey.room.exits() {
                if !self.sites.iter().any(|s| {
                    s.key == 512 + entry as usize
                        && matches!(s.kind, SiteKind::Prague(Visit::Door(_) | Visit::Passage(_)))
                }) {
                    return Err(format!("Missing exit {entry} in {}", c.title()));
                }
            }
            for &(key, _, visit, label) in c.journey.markers() {
                if c.journey.room == Night && c.journey.sword && visit == Visit::Sword {
                    continue;
                }
                if !self
                    .sites
                    .iter()
                    .any(|s| s.key == key && s.kind == SiteKind::Prague(visit))
                {
                    return Err(format!("Missing {label} ({key}) in {}", c.title()));
                }
            }
        }
        // The detached viewer needs a fully loaded level, never the film
        // or story cue at its entrance. In particular Sunrise would suppress
        // atmospheric lighting while the preview clock was paused.
        if self.lab.dedicated && matches!(c.journey.room, Place(_)) {
            return Ok(());
        }
        if matches!(c.journey.room, Place(_))
            && (c.at.is_none() || c.journey.room == Place(45) && c.journey.story.tower.captured)
        {
            self.story.threshold_ms = 900;
        }
        if c.returning() && c.journey.room == EastGate && c.journey.entry == 1 && c.at.is_none() {
            self.story.threshold_ms = 900;
        }
        let mut failed = None;
        if c.journey.room == Place(74)
            && !self.startup
            && let Some(dir) = &self.saves
        {
            let path = dir.join(resume::MEDIEVAL);
            if !c.journey.story.castle.fallen && c.at.is_none()
                || Campaign::read(&path)
                    .ok()
                    .is_none_or(|old| old.loot_seed != c.loot_seed)
            {
                failed = c.save(&path).err();
            }
        }
        if let Some(end) = c.journey.story.cathedral.ending {
            self.story.film = Some(
                Film::Ending(end)
                    .open(root)
                    .map_err(|e| format!("{} film: {e}", end.file()))?,
            );
        } else if let Some(cue) = final_cue {
            self.story.queued = Some(cue);
        } else if c.journey.room == Place(108) && c.at.is_none() {
            self.story.cathedral_ms = 1;
        } else if c.journey.room == Place(92) && c.journey.story.voyage.dream {
            self.story.film = Some(
                Film::NewYork
                    .open(root)
                    .map_err(|e| format!("New York film: {e}"))?,
            );
        } else if c.journey.room == Place(74) && c.journey.story.castle.fallen {
            self.story.film = Some(
                Film::Awakening
                    .open(root)
                    .map_err(|e| format!("Awakening film: {e}"))?,
            );
        } else if c.journey.room == Place(43) && !c.journey.story.tower.sunrise {
            self.story.film = Some(
                Film::Sunrise
                    .open(root)
                    .map_err(|e| format!("Sunrise film: {e}"))?,
            );
        } else if c.journey.room == Refuge && c.vitae().is_none() {
            match Film::Embrace.open(root) {
                Ok(film) => self.story.film = Some(film),
                Err(e) => {
                    log::warn!("Embrace film unavailable ({e}). Continuing with Ecaterina.");
                    self.complete_embrace();
                    return Ok(());
                }
            }
        } else if c.journey.room == Patrol && !c.journey.watch.sunset {
            match Film::Sunset.open(root) {
                Ok(film) => self.story.film = Some(film),
                Err(e) => {
                    log::warn!("Sunset unavailable ({e})");
                    self.campaign.journey.watch.sunset = true;
                    self.story.before = Some(Before::ClockTower);
                    self.note = self.campaign.objective().into();
                    return Ok(());
                }
            }
        } else if beginning {
            match Film::Prague.open(root) {
                Ok(intro) => self.story.film = Some(intro),
                Err(e) => {
                    log::warn!(
                        "Prague introduction unavailable ({e}). Starting with the in-engine opening."
                    );
                    self.story.view = 1;
                }
            }
        } else {
            self.story.queued = match c.journey.room {
                Place(i) => c.journey.story.entry(i),
                Refuge if c.vitae().is_some_and(|v| !v.instructed) => Some(Cue::Awaken),
                Patrol | Assault => c.journey.watch.pending(c.journey.room),
                Night if c.level().defeated.len() == 2 => Some(Cue::Collapse),
                Recovery => Some(Cue::Recovery),
                OldTown if c.journey.reported && !c.journey.cheered => Some(Cue::Residents),
                OldTown if !c.journey.warning => Some(Cue::Street),
                Thomas if c.returning() && !c.journey.reported => Some(Cue::Report),
                Convent if c.journey.reported && !c.journey.watch.reunion => Some(Cue::Reunion),
                Inn if c.inn_waits() => Some(Cue::BartenderReturn),
                Mines if c.done() && c.journey.oath.is_some() && !c.journey.farewell => {
                    Some(Cue::Ending)
                }
                _ => None,
            };
            self.story.before = reel::opening(c, self.story.queued);
            // The first day in the convent begins in the dark, once.
            if c.journey.room == Convent && self.campaign.journey.story.marks.insert(18) {
                self.story.fade_in(2_000);
            }
        }
        let c = &self.campaign;
        if c.city() {
            self.note = c.objective().into();
        }
        if let Some(e) = failed {
            self.message(format!("Medieval checkpoint failed. {e}"));
        }
        Ok(())
    }

    pub(in crate::gate) fn cast_motion(h: &Handle, id: i32, name: &str, base: bool) {
        if let Some(key) = vtm_game::rpg::combat::world::body_key(name) {
            Animation::stop_action(h, id);
            Animation::play_script_motion(h, id, i32::from(key), base, 30.);
        }
    }
    pub(in crate::gate) fn ready_cast(&mut self, h: &Handle) {
        if self.story.posed {
            return;
        }
        self.story.posed = true;
        self.settle_callers(h);
        self.settle_arrival(h);
        self.settle_passer(h);
        self.settle_convent(h);
        let Place(i @ 40..) = self.campaign.journey.room else {
            return;
        };
        let cast = h
            .run(|r, _| {
                r.world
                    .things
                    .iter()
                    .enumerate()
                    .filter(|(k, t)| {
                        t.thing_type == 0
                            && !r.gone[*k]
                            // The fallen of an earlier visit stay down.
                            && !r.scene.remains.contains_key(k)
                            && t.motion_set.is_some()
                            && self.units.iter().all(|u| u.key != *k)
                    })
                    .map(|(k, _)| (r.guid(k), acting::own_pose(Place(i), k).unwrap_or("stand")))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for (id, pose) in cast {
            Self::cast_motion(h, id, pose, true);
        }
    }
    pub(in crate::gate) fn release_shot(&mut self, h: &Handle) {
        if self.campaign.journey.room == Place(54)
            && let Some(id) = h.run(|r, _| r.guid(40))
        {
            Self::cast_motion(h, id, "special1", true);
        }
        self.story.silence(h);
        // The next picture of a scene may only be there a moment later. Until then this one stays.
        let stays = self.subtitled();
        if !stays {
            self.story.bounce = None;
        }
        self.story.level(h, 1.);
        h.camera(|camera, world| {
            if stays {
                camera.part(world);
            } else {
                camera.release(world);
            }
            camera.frame_melee();
        });
        self.hud.anchor = None;
        self.hud.detached = false;
        self.hud.zones.clear();
    }

    fn opening_pan(&mut self, h: &Handle, index: u8) {
        let hero = self.hero().id;
        if index == 1 {
            // Both the sheet and Christof use the same local origin and orientation.
            if let Some(place) = PartyPlaces::place_records(h, PlaceTable::Conversation)
                .and_then(|places| places.iter().position(|p| p.key == 0 && p.order == 0))
            {
                PartyPlaces::place_member(h, hero, PlaceTable::Conversation, place);
            }
            let sheet = ThingRegistry::spawn(h, hero, "chrisAwakenSheet");
            if sheet != 0 {
                // This motion has two adjacent full-volume clothing events.
                // Play a single rustle before the gasp.
                let silent = h.run(|_, i| i.codex.flag("SILENT")).unwrap_or(0);
                ThingRegistry::set_thing_flags(h, sheet, 1 | silent as i32);
                self.story.sheet = Some(sheet);
            }
            Animation::play_script_motion(h, hero, 189, false, 30.);
        } else if index == 2 {
            let duration = Animation::play_script_motion(h, hero, 188, false, 30.);
            if let Some(sheet) = self.story.sheet {
                Animation::play_script_motion(h, sheet, 188, false, 30.);
            }
            log::info!("Convent awakening motion {duration} ms");
        } else if self.story.view != 0 {
            Animation::stop_action(h, hero);
            if let Some(sheet) = self.story.sheet.take() {
                ThingRegistry::remove(h, sheet);
            }
        }
        self.story.view = index;
        self.story.elapsed = 0;
        let (file, seconds): (&[u8], f32) = match index {
            1 => (b"Intro1.ncp", 4.4),
            2 => (b"GetUpChris.ncp", RISE_MS as f32 / 1000.),
            _ => {
                self.story.view = 0;
                self.release_shot(h);
                self.note = self.campaign.objective().into();
                return;
            }
        };
        let ok = h
            .run(|r, i| {
                let mut loaded = path::load(&i.res, &i.fs, file);
                if index == 2
                    && let Ok(path) = &mut loaded
                {
                    follow_rise(path);
                }
                let end = loaded
                    .as_ref()
                    .ok()
                    .and_then(|p| p.keys.last())
                    .map_or(1., |k| k.time);
                r.camera.play_path(
                    loaded,
                    (end / seconds).max(0.01),
                    path::PathCaller {
                        instance: 0,
                        viewer: 0,
                    },
                )
            })
            .unwrap_or(false);
        if !ok {
            self.opening_pan(h, index + 1);
        } else if index == 1 {
            self.opening_sound("Anezka_Scream_8", [984., -328., 0.], 0.6);
            self.story.fade_in(1_000);
        }
    }

    fn speaker(&self, t: &Talk) -> (usize, usize) {
        self.line_of(t, &t.speaker, 0)
    }
    /// Who says the line of `name` that comes `ahead` lines after the running one, and to whom.
    fn line_of(&self, t: &Talk, name: &str, ahead: usize) -> (usize, usize) {
        let said = self.voice(t.cue, name);
        match t.delivered_node() {
            Some((_, node)) => at_the_factory(t.cue, node + ahead, said),
            None => said,
        }
    }
    /// Who says the lines of `name` in this scene, and to whom.
    fn voice(&self, cue: Cue, name: &str) -> (usize, usize) {
        let hero = self
            .units
            .iter()
            .find(|u| u.person == Some(Person::Christof))
            .map_or(self.hero().key, |u| u.key);
        // CNVT_7_1 places the observers together on a separate cutscene set.
        if cue == Cue::Witness {
            match name {
                "Ecat" => return (59, 58),
                "Cosmas" => return (58, 59),
                _ => (),
            }
        }
        let partner = match self.campaign.journey.room {
            Place(103) if matches!(cue, Cue::WarehouseEntry | Cue::Smack | Cue::ThorneGone) => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Samuel))
                .map_or(hero, |u| u.key),
            Place(103) => 252,
            Place(105) if cue == Cue::PinkExposed => 90,
            Place(105) if cue == Cue::AfterAlAttack => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Pink))
                .map_or(hero, |u| u.key),
            Place(105) => 91,
            Place(106) => 117,
            Place(107) if cue == Cue::BrokenLibussa => 97,
            Place(107) if name.starts_with("Anezka") => 93,
            Place(107) => 96,
            Place(108) if cue == Cue::WallWhisper => 50,
            Place(108) if self.story.memory != 0 => self.story.memory,
            Place(108) => 33,
            Place(113) => 43,
            Place(114) => 12,
            Place(98) if matches!(cue, Cue::OrsiOffice | Cue::OrsiToss) => 106,
            Place(98) => match name {
                "Teta" => 108,
                "Zil" => 109,
                _ => 107,
            },
            Place(94) if matches!(cue, Cue::WherePainting | Cue::NoInvite | Cue::EnterFactory) => {
                FACTORY_GUARDS[0]
            }
            Place(112) => 33,
            Place(102) if cue == Cue::Chamber => 50,
            // Dev/Null is heard from the line that the coterie has tapped.
            Place(102) if name == "DevNull" => 52,
            Place(99..=102) => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Samuel))
                .map_or(hero, |u| u.key),
            Place(93) => match name {
                "Samuel" => 127,
                "MDNos1" => 126,
                "Homeless" => 120,
                _ if cue == Cue::SaveSamuel => 127,
                _ => 128,
            },
            Place(109) => 55,
            Place(111) => 33,
            Place(92) if cue == Cue::Stowaways && name == "MDNos1" => 40,
            Place(92) if cue == Cue::Stowaways => 41,
            Place(92) if cue == Cue::InterpolDie => 39,
            Place(92 | 110) => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Lily))
                .map_or(hero, |u| u.key),
            Place(70) => 17,
            Place(71) => match name {
                "Rev1" => 224,
                "Rev2" => 223,
                "Rev3" => 222,
                _ => 201,
            },
            Place(74) if name == "Libussa" => 48,
            Place(74) => 50,
            Place(85) if cue == Cue::SetiteGuard => 102,
            Place(89) if cue == Cue::BarterHeart => 164,
            Place(89) if cue == Cue::HeartChoice => hero,
            Place(85) if cue == Cue::Proposition => 97,
            Place(85) => 108,
            Place(86) | Place(89) if cue != Cue::Lucretia => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Lily))
                .map_or(hero, |u| u.key),
            Place(87) => 365,
            Place(89) => 176,
            Place(78) if cue == Cue::Mugger => 53,
            Place(91) if cue == Cue::MeetPink => 48,
            Place(91) => 45,
            Place(90) => 53,
            Place(79) if cue == Cue::BrothelLead && name == "Otto" => {
                if self.campaign.journey.story.temple.heart {
                    82
                } else {
                    65
                }
            }
            Place(78 | 79) => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Pink))
                .map_or(hero, |u| u.key),
            Place(75) if name == "Society2" => 242,
            Place(75) if name == "Society3" => 247,
            Place(75) if cue == Cue::FirstMember => 223,
            Place(77) if matches!(cue, Cue::Father | Cue::Spill | Cue::Exposure) => 126,
            Place(66) => 34,
            Place(47) => 37,
            Place(59) if matches!(cue, Cue::EtriusFirst | Cue::EtriusNext | Cue::EtriusEnd) => 63,
            Place(59) if cue == Cue::HexDoor => 64,
            Place(60) if cue == Cue::Virstania => 162,
            Place(62) if cue == Cue::HexLibrary => 314,
            Place(52) if cue == Cue::CellOrsi => 407,
            Place(52) if cue == Cue::TeutonPatrol => 412,
            Place(52) => 363,
            Place(45) if cue == Cue::Captured => 110,
            Place(45) if cue == Cue::Shadows => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Erik))
                .map_or(hero, |u| u.key),
            Place(45) if matches!(cue, Cue::MeetLuther | Cue::LutherReturn | Cue::LutherDawn) => {
                116
            }
            Place(48) if cue == Cue::FrogKeeper => 58,
            Place(48) => match name {
                "Zil" => 61,
                "Teta" => 62,
                _ => 56,
            },
            Place(54) if name == "Kazi" => 43,
            Place(54) => 40,
            Place(56) => 61,
            Place(53) => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Erik))
                .map_or(hero, |u| u.key),
            Place(33) if cue == Cue::Prisoners => 217,
            Place(34) => 37,
            Place(35) if cue == Cue::Ardan => 30,
            Place(6) if self.campaign.journey.story.chantry.done => 35,
            Place(37) => 135,
            Place(38) if name == "Vaclav" => 211,
            Place(23) if self.campaign.journey.story.tunnels.arm => {
                if name.starts_with("Ecat") {
                    28
                } else {
                    29
                }
            }
            Place(23) => match name {
                "Cosmas" => 28,
                "Ecat" => 29,
                _ => 30,
            },
            Place(6) if self.campaign.journey.story.asked_for_vitae() => 35,
            Place(6) if self.campaign.journey.story.serena() => {
                if name == "Cosmas" {
                    36
                } else {
                    38
                }
            }
            // The girl who runs from the golem.
            Place(21) if name == "Ped" => 127,
            Place(21) if self.campaign.journey.story.commissioned() => 105,
            Place(21) if matches!(cue, Cue::JosefFirst | Cue::JosefSecond | Cue::JosefAgain) => 133,
            Place(17) if cue == Cue::SerenaHaven => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Serena))
                .map_or(hero, |u| u.key),
            Place(21)
                if matches!(cue, Cue::Mendel | Cue::MendelAgain | Cue::MendelShem)
                    && name != "Wilhem" =>
            {
                130
            }
            Place(18) if name.starts_with("Ser") => 54,
            Place(18) if matches!(cue, Cue::GarinolShem | Cue::GarinolReturn) => 53,
            Place(31) if name.starts_with("Merc") => 230,
            Place(29) if name == "CappadocianFemaleConv1" => 348,
            Place(29) if name == "CappadocianFemaleConv2" => 347,
            Place(20) => 15,
            Place(6) if self.campaign.journey.story.university_first() => 33,
            Place(6) if name == "Cosmas" => 35,
            Place(6) if name == "Wilhem" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Wilhem))
                .map_or(33, |u| u.key),
            Place(6) => 36,
            Place(12) if name == "Libussa" => {
                if self.campaign.journey.story.city.delayed() {
                    106
                } else {
                    107
                }
            }
            Place(13) => 36,
            Place(14) => 51,
            Place(16) => 56,
            Place(_) => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Wilhem))
                .map_or(hero, |u| u.key),
            Night | Recovery => 61,
            Refuge if name == "Cosmas" => 28,
            Refuge => 29,
            Convent if cue == Cue::Vigil => 40,
            Convent if self.campaign.journey.reported => 41,
            Convent => 38,
            Patrol if cue == Cue::Raid => match name {
                "Rev4" => 118,
                "Rev3" => 119,
                _ => 130,
            },
            Assault => match name {
                "Rev1" => 66,
                "Rev2" => 62,
                "Geza" => 64,
                "Nun" => 63,
                "Anezka" => 65,
                _ => 65,
            },
            OldTown if cue == Cue::Stranger => 110,
            OldTown if cue == Cue::Knights => 109,
            OldTown if cue == Cue::Residents => match name {
                "Prague4" => 109,
                "Prague3" => 110,
                _ => 108,
            },
            OldTown => 108,
            Smithy => 35,
            Inn => 53,
            EastGate => 57,
            Thomas => 24,
            Shop => 53,
            Mines if cue == Cue::Ahzra => 43,
            _ => hero,
        };
        // The letter is heard in voice-over while Christof reads it.
        if matches!(cue, Cue::AnezkaLetter | Cue::Document(_)) {
            return (hero, partner);
        }
        let who = match name {
            "Christof" => hero,
            "Samuel" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Samuel))
                .map_or(partner, |u| u.key),
            "Lily" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Lily))
                .map_or(partner, |u| u.key),
            "Pink" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Pink))
                .map_or(partner, |u| u.key),
            "Erik" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Erik))
                .map_or(partner, |u| u.key),
            "Serena" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Serena))
                .map_or(partner, |u| u.key),
            "Wilhem" => self
                .units
                .iter()
                .find(|u| u.person == Some(Person::Wilhem))
                .map_or(partner, |u| u.key),
            "Geza" if self.campaign.journey.room == Recovery => 60,
            "StJohn4" => 53,
            "StJohn3" => 57,
            _ => partner,
        };
        (who, if who == hero { partner } else { hero })
    }

    /// Place only the rendered cast on the scene's dialogue marks. A conversation
    /// triggered by an attack must leave both sides at the same tactical range.
    pub(in crate::gate) fn pose_company(&self, h: &Handle, mark: Option<i32>) {
        h.run(|r, _| {
            let places = r.world.conversation_places().to_vec();
            let marks: Vec<_> = places
                .iter()
                .map(|p| PlaceKey {
                    key: p.key,
                    order: p.order as _,
                })
                .collect();
            let team = &self.units[..self.team()];
            for (order, u) in team
                .iter()
                .filter(|u| u.person == Some(Person::Christof))
                .chain(team.iter().filter(|u| u.person != Some(Person::Christof)))
                .enumerate()
            {
                // Most marks carry no numbers: the n-th person takes the n-th of them.
                match mark.and_then(|key| find_place(&marks, key, order + 1)) {
                    Some(i) => world::place_on(r, u.key, &places[i]),
                    None => world::place(r, u.key, u.at),
                }
            }
        });
    }
    pub(in crate::gate) fn start_talk(&mut self, h: &Handle, cue: Cue) {
        self.stop(h);
        self.voyage_shot(h, cue);
        self.docks_shot(h, cue);
        self.sewer_shot(h, cue);
        self.cathedral_shot(h, cue);
        self.factory_shot(h, cue);
        self.warehouse_shot(h, cue);
        self.let_in(h, cue);
        if let Some(mark) = angles::mark(cue) {
            self.pose_company(h, Some(mark));
        }
        self.hud.pinned = None;
        self.story.shop = None;
        self.story.queued = None;
        if self.story.voices.is_none() {
            self.story.voices = h.run(|_, i| dialogue::voices(i));
        }
        self.story.talk = h.run(|_, i| Talk::load(cue, i)).flatten();
        if self.story.talk.is_none() || self.story.voices.is_none() {
            log::error!("Missing conversation {} in local data", cue.file());
            self.story.talk = None;
            self.finish_talk(h, cue, &[], 0);
            return;
        }
        if matches!(
            cue,
            Cue::MountainMob
                | Cue::Revenants
                | Cue::FirstMember
                | Cue::FindHeart
                | Cue::BarterHeart
                | Cue::HeartChoice
        ) {
            self.pose_company(h, Some(0));
        }
        self.story.level(h, 0.42);
        if let Some(talk) = self.story.talk.take() {
            original::light_up(h);
            self.script_starts(h, cue);
            let marked = angles::mark(cue).or(self.story.originals.mark).is_some();
            self.spread_company(h, &talk, marked);
            self.story.talk = Some(talk);
            self.open_eyes(h, cue);
        }
        self.next_line(h, Action::Advance);
    }

    /// The choice over the heart opens with Christof and Lily in the picture. Hands, heart and
    /// motions come from the original script.
    fn film_heart(&mut self, h: &Handle, t: &Talk) {
        if (t.cue, t.line, t.pauses) != (Cue::HeartChoice, 0, 0) {
            return;
        }
        let role = |p| {
            let mut units = self.units.iter();
            units.find(|u| u.person == Some(p)).map(|u| u.key)
        };
        if let (Some(chris), Some(lily)) = (role(Person::Christof), role(Person::Lily)) {
            self.frame_speaker(h, chris, lily);
        }
    }
    fn next_line(&mut self, h: &Handle, command: Action) {
        let Some(mut talk) = self.story.talk.take() else {
            return;
        };
        if talk.waiting && !matches!(command,Action::Answer(i) if i<talk.choices.len()) {
            self.story.talk = Some(talk);
            return;
        }
        if let Action::Answer(i) = command
            && talk.waiting
            && let Some(key) = talk.pages.key(i)
        {
            self.campaign.notes.say(key);
        }
        self.story.silence(h);
        self.story.originals.acts.clear();
        let Some(sound) = talk.next(self.story.voices.as_ref().unwrap(), command) else {
            let skipped = command == Action::Skip;
            if self.script_ends(h, talk.cue, &talk.branch, talk.result, skipped) {
                return;
            }
            self.release_shot(h);
            self.finish_talk(h, talk.cue, &talk.branch, talk.result);
            return;
        };
        let before = self.places_before(h);
        self.film_heart(h, &talk);
        self.serpent_line(h, &talk);
        self.story.lens.speak(0);
        let staged = if talk.cue == Cue::OrsiToss {
            self.toss_line(h, &mut talk)
        } else {
            self.stage_node(h, &talk)
        };
        if talk.waiting || talk.delay {
            self.fall_silent(h);
            self.wait_for_answer(&talk);
            if !staged {
                self.film_node(&talk);
            }
            if angles::struck(talk.cue, talk.delivered_node()) {
                let (actor, listener) = self.speaker(&talk);
                self.frame_speaker(h, listener, actor);
            }
        } else {
            let (actor, listener) = self.two_of(h, &talk);
            self.act_line(h, actor, listener);

            // An original track shows this line first, or all of it.
            let mut cast = None;
            let guid = if staged {
                let owner = self.story.track.is_some();
                let people = if owner && self.subtitled() {
                    self.cast(h, actor, listener)
                } else {
                    None
                };
                self.follow_track(h, people);
                h.run(|r, _| r.guid(actor))
            } else if self.eye_closes() {
                h.run(|r, _| r.guid(actor))
            } else {
                cast = self.cast(h, actor, listener);
                cast.as_ref().map(|c| c.guid)
            };
            let length = if sound.is_empty() {
                None
            } else {
                self.story
                    .play(h, &sound, guid, talk.cue == Cue::VisitAnezka)
            };
            self.story.heard = guid.map(|_| actor);
            talk.voiced = length.is_some_and(|n| n > 0);
            let duration = length
                .filter(|&n| n > 0)
                .unwrap_or_else(|| (talk.text.len() as u32 * 58).clamp(1700, 14500));
            talk.timer = talk.timer.saturating_add(duration + 320);
            self.story.lens.speak(duration);
            // The camera knows how long the line is and plans its cuts.
            self.read_line(h, &talk);
            self.plan_line(h, &talk, (actor, listener), duration, cast.is_none());
            if let Some(cast) = cast {
                self.film(h, &cast, duration + 320, Beat::Line);
            }
        }
        let choice = talk.waiting && self.subtitled();
        let pair = choice.then(|| self.two_of(h, &talk));
        self.story.talk = Some(talk);
        if let Some((actor, listener)) = pair {
            self.film_choice(h, actor, listener);
        }
        self.ease_places(h, &before);
    }

    /// Who speaks, and to whom. The original's view names the right one where several stand around.
    fn two_of(&self, h: &Handle, talk: &Talk) -> (usize, usize) {
        let (actor, listener) = self.speaker(talk);
        let turned = self.turned_to(h, actor);
        if let Some(to) = turned.filter(|to| *to != listener) {
            log::debug!(
                "Eye {:?} {:?}: {actor} speaks to {to}, not {listener}",
                talk.cue,
                talk.delivered_node()
            );
        }
        (actor, turned.unwrap_or(listener))
    }

    /// How long the picture goes dark before the journey. The last walk ends more slowly.
    pub(in crate::gate) fn road_ms(&self) -> u32 {
        if self.campaign.journey.room == LastWalk {
            2_000
        } else {
            900
        }
    }

    pub(in crate::gate) fn scene_tick(&mut self, h: &Handle, dt: u32, command: Option<Action>) {
        if !self.story.credits.is_empty() {
            self.story.elapsed = self.story.elapsed.saturating_add(dt);
            if command == Some(Action::Skip) || self.story.elapsed > self.story.credit_duration() {
                self.story.credits.clear();
                self.story.elapsed = 0;
                self.act(h, Action::Title);
            }
            return;
        }
        if self.play_before(
            h,
            dt,
            matches!(command, Some(Action::Skip | Action::Advance)),
        ) {
            return;
        }
        if self.story.cathedral_ms > 0 {
            self.cathedral_tick(h, dt, command == Some(Action::Skip));
            return;
        }
        if self.story.lift_ms > 0 {
            self.office_lift_tick(h, dt, command == Some(Action::Skip));
            return;
        }
        if self.story.skiff_ms > 0 {
            self.skiff_tick(h, dt, command == Some(Action::Skip));
            return;
        }
        if self.story.ship_ms > 0 {
            self.stowaway_tick(h, dt, command == Some(Action::Skip));
            return;
        }
        if self.story.castle_ms > 0 {
            self.castle_tick(h, dt, command == Some(Action::Skip));
            return;
        }
        if let Some((elapsed, next)) = self.story.road.take() {
            let whole = self.road_ms();
            let elapsed = if command == Some(Action::Skip) {
                whole
            } else {
                elapsed.saturating_add(dt).min(whole)
            };
            let t = elapsed as f32 / whole as f32;
            self.story.level(h, 1. - t * t * (3. - 2. * t));
            if elapsed < whole {
                self.story.road = Some((elapsed, next));
            } else {
                self.reload = Some(*next);
            }
            return;
        }
        self.story.seal_ms = self.story.seal_ms.saturating_sub(dt);
        if self.story.change_ms > 0 {
            let old = self.story.change_ms;
            let now = if command == Some(Action::Skip) {
                3100
            } else {
                old.saturating_add(dt)
            };
            self.story.change_ms = now;
            if old == 1
                && let Some(erik) = self.units.iter().find(|u| u.person == Some(Person::Erik))
            {
                let id = erik.id;
                let at = erik.at;
                h.run(|r, i| {
                    let p = path::load(&i.res, &i.fs, b"HexEtriusLookAtErik.ncp");
                    r.camera.play_path(
                        p,
                        1.,
                        path::PathCaller {
                            instance: 0,
                            viewer: 0,
                        },
                    );
                });
                Self::cast_motion(h, id, "hit", false);
                self.opening_sound("erik_transform_whoosh", at, 0.31);
            }
            if now >= 3100 {
                self.story.change_ms = 0;
                self.release_shot(h);
                self.finish_change();
            }
            return;
        }

        if self.story.queued == Some(Cue::MissingWindow)
            && !self.missing_window(h, dt, command == Some(Action::Skip))
        {
            return;
        }
        if self.script_closes(h, dt, command.is_some())
            || self.script_beats(h, dt, command.is_some())
        {
            return;
        }
        if let Some(cue) = self.story.queued {
            self.script_leads(h, cue);
            if self.script_waits(h, cue, dt, command.is_some()) || self.script_told(h, cue) {
                return;
            }
        }
        if self.story.queued.is_none() && self.script_greets(h) {
            return;
        }
        if let Some(cue) = self.story.queued.take() {
            if cue == Cue::Cry {
                self.opening_sound("Anezka_Scream_10", [257., -1280., 0.], 0.65);
            }
            if cue != Cue::LutherDawn || !self.dawn_breaks(h) {
                self.start_talk(h, cue);
            }
            return;
        }
        if let Some(intro) = &self.story.film {
            let (film, duration) = (intro.film, intro.duration());
            if self.story.elapsed == 0 {
                self.story.level(h, 0.);
                let (name, audio) = film.tracks();
                if self.story.play(h, audio, None, false).is_none() {
                    log::warn!("{name} soundtrack unavailable. Check the prepared movie media.");
                } else {
                    log::info!("Playing {name} with sound ({duration} ms)");
                }
            }
            self.story.elapsed = self.story.elapsed.saturating_add(dt.max(1));
            if command.is_some() || self.story.elapsed >= duration {
                self.story.silence(h);
                self.story.film = None;
                self.story.level(h, 1.);
                if matches!(film, Film::Ending(_)) {
                    self.story.elapsed = 0;
                    self.story.credits = h.run(|_, i| dialogue::credits(i)).unwrap_or_default();
                    if self.story.credits.is_empty() {
                        log::error!("Missing credits.nls");
                        self.act(h, Action::Title);
                    }
                    return;
                }
                if film == Film::NewYork {
                    self.story.elapsed = 0;
                    self.reload = self.snapshot().land();
                    if self.reload.is_none() {
                        self.message("Could not disembark. Load the London checkpoint.")
                    }
                    return;
                }
                if film == Film::Awakening {
                    self.story.elapsed = 0;
                    self.reload = self.snapshot().to_london();
                    if self.reload.is_none() {
                        self.message("Could not transfer the coterie. Load Vyšehrad.");
                    }
                    return;
                }
                if film == Film::Sunrise {
                    self.story.elapsed = 0;
                    self.campaign.journey.story.tower.sunrise = true;
                    self.start_clock();
                    self.story.before = Some(Before::Gear);
                    self.save(false);
                    return;
                }
                if film == Film::Embrace {
                    self.complete_embrace();
                    return;
                }
                if film == Film::Sunset {
                    self.campaign.journey.watch.sunset = true;
                    self.story.elapsed = 0;
                    self.story.before = Some(Before::ClockTower);
                    self.save(false);
                    return;
                }
                // Consume a skip on the film. The following in-engine shot
                // must receive its own press, just as on a natural handoff.
                self.opening_pan(h, 1);
                self.story.elapsed = 1;
            }
            return;
        }
        if self.story.view != 0 {
            let index = self.story.view;
            if self.story.elapsed == 0 {
                self.opening_pan(h, index);
            }
            let before = self.story.elapsed;
            self.story.elapsed = before.saturating_add(dt.max(1));
            // Time sound cues and the handoff from the motion, even on a skipped frame.
            let done = if index == 2 {
                if before < 2200 && self.story.elapsed >= 2200 {
                    self.opening_sound("clothing_pickup", self.hero().at, 0.34);
                }
                if before < 2500 && self.story.elapsed >= 2500 {
                    self.opening_sound("Christof_Gasp_5", self.hero().at, 0.44);
                }
                if self.story.elapsed >= RISE_MS {
                    self.opening_sound("Anezka_Scream_10", [984., -328., 0.], 0.6);
                }
                self.story.elapsed >= RISE_MS
            } else {
                self.story.elapsed > 5200
                    || h.camera_do(|cam| cam.path().is_none_or(|p| p.is_past_end()))
                        .unwrap_or(true)
            };
            if command.is_some() || done {
                self.opening_pan(h, index + 1);
                self.story.elapsed = 1;
            }
            return;
        }
        if let Some(v) = self.story.shop {
            if let Some(cmd) = command {
                self.trade(h, v, cmd);
            }
            return;
        }

        if let Some(talk) = &mut self.story.talk {
            talk.timer = talk.timer.saturating_sub(dt);
            if command.is_some() || !talk.waiting && talk.timer == 0 {
                self.next_line(h, command.unwrap_or(Action::Advance));
            }
        }
    }

    fn complete_embrace(&mut self) {
        let mut next = self.snapshot();
        if next.embrace() {
            self.reload = Some(next);
        }
    }

    pub(super) fn door(&mut self, h: &Handle, to: Room) {
        let j = &self.campaign.journey;
        match (j.room, to) {
            (Assault, Patrol) if j.watch.locket => {
                self.reload = Some(self.snapshot().enter(LastWalk, 4))
            }
            (Convent, _) if j.reported => self.message(self.campaign.objective()),
            (Patrol, Assault) if !j.watch.heard => {
                self.message("The sisters are inside. Defend the streets.")
            }
            (Assault, _) if !j.watch.locket => self.message(self.campaign.objective()),
            (Patrol, Thomas) if j.watch.raid || j.watch.heard => {
                self.message("Anezka is in danger. Hurry to the convent.")
            }
            (EastGate, Mines) if self.campaign.returning() => self.travel(Mines),
            (EastGate, Mines) if !j.guards => self.start_talk(h, Cue::Guards),
            (EastGate, Mines) => self.start_talk(h, Cue::Mine),
            (OldTown, Smithy) if !j.outside_smith => self.start_talk(h, Cue::OutsideSmith),
            (Lane, Shop) if !j.outside_shop => self.start_talk(h, Cue::OutsideShop),
            (Shop, Lane) if j.unorna && !j.goodbye => self.start_talk(h, Cue::Goodbye),
            (Place(112), _) => self.climb_out(h, to),
            _ => self.travel(to),
        }
    }

    pub(super) fn speak(&mut self, h: &Handle, v: Visit) {
        let j = &self.campaign.journey;
        let cue = match v {
            Visit::Anezka if j.reported && !j.watch.reunion => Cue::Reunion,
            Visit::Archbishop if j.room == Convent && j.watch.reunion => Cue::Vigil,
            Visit::Anezka if self.hero().f.wounds != 0 || self.campaign.infected => Cue::Heal,
            Visit::Anezka => Cue::Prayer,
            Visit::Knights => Cue::Knights,
            Visit::Stranger => Cue::Stranger,
            Visit::Keeper => Cue::Inn,
            Visit::Guards if self.campaign.returning() => Cue::GateReturn,
            Visit::Guards if j.guards => Cue::Returning,
            Visit::Guards => Cue::Guards,
            Visit::Archbishop if j.watch.sworn => Cue::GezaNight,
            Visit::Archbishop if j.reported => {
                self.message("Geza has heard your report. Return to the convent.");
                return;
            }
            Visit::Archbishop if self.campaign.returning() => Cue::Report,
            Visit::Archbishop if j.archbishop => Cue::GezaAgain,
            Visit::Archbishop => Cue::Geza,
            Visit::Smith | Visit::Unorna => {
                self.at_counter(h, v);
                return;
            }
            _ => return,
        };
        self.start_talk(h, cue);
    }

    fn finish_talk(&mut self, h: &Handle, cue: Cue, branch: &[u8], result: i32) {
        self.restore_dialogue_set(h, cue);
        self.story.track = None;
        if angles::mark(cue)
            .or(self.story.originals.mark.take())
            .is_some()
        {
            self.pose_company(h, None);
        }
        if std::mem::take(&mut self.story.water_continues) {
            self.release_shot(h);
        }
        if matches!(cue, Cue::BarterHeart | Cue::HeartChoice | Cue::FindHeart) {
            self.pose_company(h, None);
            h.run(|r, _| {
                for i in 0..self.team() {
                    Self::dress(&self.campaign.sheet(i).bag, r, self.units[i].key)
                }
            });
        }
        self.end_acting(h);
        if self.end_chronicle_talk(h, cue, branch, result) {
            self.settle_presence(h);
            return;
        }
        if self.end_small_talk(cue, result) {
            self.refresh(h);
            self.note = self.campaign.objective().into();
            self.save(false);
            return;
        }
        let j = &mut self.campaign.journey;
        match cue {
            Cue::Collapse => {
                self.reload = Some(self.snapshot().enter(Recovery, 0));
                return;
            }
            Cue::Recovery => {
                let brave = branch == b"ev_brave";
                self.log(format!(
                    "The morning with Anezka: Humanity {} and 5 XP.",
                    if brave { "+1" } else { "-1" }
                ));
                self.reload = Some(self.snapshot().daylight(brave));
                return;
            }
            Cue::Awaken => {
                if let Some(v) = &mut j.vitae {
                    v.instructed = true;
                }
            }
            Cue::Street => j.warning = true,
            Cue::Residents => j.cheered = true,
            Cue::OutsideSmith => {
                j.outside_smith = true;
                self.travel(Smithy);
                return;
            }
            Cue::OutsideShop => {
                j.outside_shop = true;
                self.travel(Shop);
                return;
            }
            Cue::Goodbye => {
                j.goodbye = true;
                self.travel(Lane);
                return;
            }
            Cue::Guards => j.guards = true,
            Cue::Mine => {
                self.travel(Mines);
                return;
            }
            Cue::Heal => {
                self.units[HERO].f.wounds = 0;
                self.units[HERO].f.bashing = 0;
                self.campaign.infected = false;
                self.refresh(h);
                self.message("Anezka tended your wounds.");
            }
            Cue::Inn if !j.inn => {
                j.inn = true;
                self.campaign.bag.add(Item::Major, 1);
                self.refresh(h);
                self.message("The innkeeper gave you a greater elixir.");
            }
            Cue::Geza => j.archbishop = true,
            Cue::Reunion if !j.watch.reunion => {
                j.watch.reunion = true;
                self.log("You met Anezka again   /   +15 XP".into());
            }
            Cue::Vigil => {
                j.watch.sworn = true;
                self.reload = Some(self.snapshot().enter(Patrol, 4));
                return;
            }
            Cue::Raid | Cue::Siege => {
                if cue == Cue::Raid {
                    j.watch.raid = true;
                } else {
                    j.watch.alarm = true;
                }
                self.save(false);
                if cue == Cue::Siege {
                    self.nun_prays(h);
                }
                if !self.resume_opening(h) {
                    self.detect(h);
                }
                return;
            }
            Cue::Cry => j.watch.heard = true,
            Cue::Witness => {
                j.watch.witness = true;
                self.story.queued = Some(Cue::Locket);
                self.settle_convent(h);
            }
            Cue::Locket if !j.watch.locket => {
                j.watch.locket = true;
                self.locket_given(h);
                self.log("You have Anezka’s locket   /   +5 XP".into());
            }
            Cue::Report if !j.reported => {
                j.reported = true;
                self.log("You reported to Geza   /   +10 XP".into());
            }
            Cue::Smith => {
                j.smith = true;
                j.golden = branch == b"ev_golden";
                if result != 3 {
                    self.story.shop = Some(Visit::Smith);
                }
            }
            Cue::Shop => {
                j.unorna = true;
                self.story.shop = Some(Visit::Unorna);
            }
            Cue::Ahzra => {
                j.faced_ahzra = true;
                self.hide_ahzra(h, false);
                self.save(false);
                if !self.resume_opening(h) {
                    self.detect(h);
                }
                return;
            }
            Cue::SaintJude => {
                j.saint_jude = true;
                self.log("You have the Amulet of Saint Jude.".into());
                self.save(false);
                if let Some(i) = self.story.mine_exit.take() {
                    self.use_site(h, i);
                }
                return;
            }
            Cue::Ending => {
                j.farewell = true;
                self.panel = Panel::Victory;
            }
            _ => (),
        }
        if !matches!(cue, Cue::Inn | Cue::Heal | Cue::Ending) {
            self.note = self.campaign.objective().into();
        }
        self.save(false);
    }

    pub(in crate::gate) fn challenge(&mut self, h: &Handle) {
        self.start_talk(h, Cue::Ahzra);
    }
    pub(in crate::gate) fn ending(&mut self, h: &Handle) {
        self.start_talk(h, Cue::Ending);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_guards_of_the_factory_take_turns() {
        let [first, second] = FACTORY_GUARDS;
        let hero = 12;
        let said = |cue, node| at_the_factory(cue, node, (first, hero));
        let waiting = [0, 1, 2, 3].map(|node| said(Cue::WherePainting, node));
        let (one, other) = ((first, second), (second, first));
        assert_eq!(waiting, [one, other, one, other]);
        for cue in [Cue::NoInvite, Cue::EnterFactory] {
            assert_eq!(
                [0, 1].map(|node| said(cue, node)),
                [(first, hero), (second, hero)]
            );
        }
        assert_eq!(said(Cue::Mendel, 1), (first, hero));
    }
}
