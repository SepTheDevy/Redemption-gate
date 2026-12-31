//! Editable per-location looks for tactical play and the standalone viewer.
use super::*;
use crate::scene3d::atmosphere;
pub(super) use crate::scene3d::atmosphere::{Look, Place};
use prague::Room;
use render::atmosphere::{Cone, Finish, Interior, Lamp};
use render::weather::Moment;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;
mod moving;
mod panel;
pub(super) use panel::AO;
mod spot;
pub(super) use spot::{Spot, TURN};
mod views;
pub(super) use views::{STOPS, visit};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edit {
    Open,
    Close,
    Hide,
    Save,
    Revert,
    Original,
    Dust,
    Flashes,
    Show,
    Torch,
    Night(bool),
    Travel(usize),
    Chapter(u8),
    Locations,
    Page(i8),
    View(usize),
    Preset(usize),
    Row(usize),
    Quality(usize),
}

/// The light the sliders belong to. Since the places have a light of their own, a slider says how
/// far a place stands from it. In files from before, the same numbers meant something else.
const LIGHT: u32 = 2;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Profiles {
    #[serde(default)]
    light: u32,
    /// One strength each for every location, independent of the room presets.
    pub occlusion: i32,
    pub glow: i32,
    pub mood: i32,
    /// Lamps that fail or flash do so gently and at most three times a second.
    pub soft_flashes: bool,
    /// Magic and gunfire may flash as often and as bright as they like.
    pub full_show: bool,
    pub day: Look,
    pub night: Look,
    pub locations: BTreeMap<String, Look>,
}
impl Default for Profiles {
    fn default() -> Self {
        Self {
            light: LIGHT,
            occlusion: 100,
            glow: 100,
            mood: 100,
            soft_flashes: true,
            full_show: false,
            day: Look::natural(false),
            night: Look::natural(true),
            locations: BTreeMap::new(),
        }
    }
}
impl Profiles {
    fn current(&mut self, place: Place) -> &mut Look {
        match place {
            Place::Night => &mut self.night,
            Place::Convent => &mut self.day,
            _ => self
                .locations
                .entry(place.name().to_owned())
                .or_insert_with(|| Look::for_place(place)),
        }
    }
    fn get(&self, place: Place) -> Look {
        match place {
            Place::Night => self.night,
            Place::Convent => self.day,
            _ => self
                .locations
                .get(place.name())
                .copied()
                .unwrap_or_else(|| Look::for_place(place)),
        }
    }
    fn load(dir: Option<&std::path::Path>) -> Self {
        dir.and_then(|d| saver::read(&d.join("lighting.json")).ok())
            .map(|b| Self::read(&b))
            .unwrap_or_default()
    }
    fn read(bytes: &[u8]) -> Self {
        let mut v = serde_json::from_slice::<Self>(bytes).unwrap_or_default();
        v.occlusion = v.occlusion.clamp(0, 200);
        v.glow = v.glow.clamp(0, 100);
        v.mood = v.mood.clamp(0, 100);
        let old = v.light != LIGHT;
        v.light = LIGHT;
        let settle = |look: &mut Look, place| {
            if old {
                // What was switched on or off stays that way.
                *look = Look {
                    enabled: look.enabled,
                    dust: look.dust,
                    quality: look.quality,
                    ..Look::for_place(place)
                };
            }
            look.sanitize(place);
        };
        settle(&mut v.night, Place::Night);
        settle(&mut v.day, Place::Convent);
        for (name, look) in &mut v.locations {
            let place = STOPS
                .iter()
                .copied()
                .find(|p| p.name() == name)
                .or_else(|| Place::by_name(name))
                .unwrap_or(Place::Interior);
            settle(look, place);
        }
        v
    }
}
#[derive(Default)]
pub(super) struct Lab {
    room: Option<Arc<Interior>>,
    pub profiles: Profiles,
    saved: Profiles,
    dir: Option<PathBuf>,
    pub place: Place,
    pub locations: bool,
    page: usize,
    torch: bool,
    selected: usize,
    drag: Option<usize>,
    message: &'static str,
    view: usize,
    /// Where the detached tour wants the party to stand, instead of the cameras of the preview.
    spot: Option<Spot>,
    reset_camera: bool,
    pub compare: bool,
    pub bypass_occlusion: bool,
    pub preview: bool,
    pub hidden: bool,
    pub dedicated: bool,
    /// Whether the eyes need a moment behind a door. Pictures that are compared must not depend on it.
    pub eyes: bool,
    /// The people of the level, and what the weather keeps from one frame to the next.
    folk: Vec<atmosphere::Body>,
    senses: RefCell<atmosphere::Senses>,
    /// Spells the detached tour wants to see. The preview shows no magic otherwise.
    pub rehearsal: Option<super::spells::Rehearsal>,
}
impl Lab {
    pub fn load(dir: Option<&std::path::Path>) -> Self {
        let profiles = Profiles::load(dir);
        Self {
            profiles: profiles.clone(),
            saved: profiles,
            dir: dir.map(std::path::Path::to_path_buf),
            ..Self::default()
        }
    }
    pub fn available(&self) -> bool {
        self.room.is_some()
    }
    pub fn occlusion(&self) -> f32 {
        if self.preview && self.bypass_occlusion {
            0.
        } else {
            self.profiles.occlusion as f32 * 0.01
        }
    }
    /// What the player and the kind of the run decide about the finished picture.
    fn finish(&self) -> Finish {
        Finish {
            glow: self.profiles.glow as f32 * 0.01,
            colour: self.profiles.mood as f32 * 0.01,
            eyes: self.eyes && !self.dedicated,
            gentle: self.profiles.soft_flashes,
        }
    }
    pub fn review(&mut self, skyline: bool) {
        if skyline {
            self.view = 4;
        }
        self.preview = true;
        self.locations = false;
        self.dedicated = true;
        self.spot = None;
        self.reset_camera = true;
        self.selected = 0;
        self.message = "";
        self.room = None;
        self.drag = None;
        self.compare = false;
        self.bypass_occlusion = false;
    }
    fn save(&mut self) {
        if let Some(dir) = &self.dir
            && campaign::write_atomic(&dir.join("lighting.json"), &self.profiles).is_ok()
        {
            self.saved = self.profiles.clone();
            self.message = "Saved";
        } else {
            self.message = "Save failed";
        }
    }
    pub fn prepare(&mut self, r: &mut Running, install: &Install) {
        self.place = Place::at(&r.world);
        let shining = crate::scene3d::glow::shining(install, &mut r.assets, &r.world);
        let paint = crate::scene3d::glow::paint(install, &r.world);
        let (room, painted) = atmosphere::geometry(&r.world, self.place, &shining, &paint);
        atmosphere::throw_light(&room, painted, &paint, self.place);
        self.room = Some(room);
        self.folk = atmosphere::folk(&r.world);
        self.senses.take();
    }
    /// Lets it rain harder or softer than the look of the place says.
    pub fn rain(&mut self, amount: f32) {
        use render::style::{Sky, Weather};
        let Some(room) = &mut self.room else { return };
        let room = Arc::make_mut(room);
        let style = Arc::make_mut(&mut room.style);
        if let Some(rain) = style.weather.iter_mut().find(|w| w.kind == Sky::Rain) {
            rain.amount = amount;
        } else {
            style.weather.push(Weather {
                kind: Sky::Rain,
                amount,
                wind: [0.9, 0.3],
                colour: None,
            });
        }
    }
}

pub(super) fn scene(night: bool) -> Campaign {
    let start = Campaign::default().opening();
    if night { start } else { start.daylight(true) }
}

impl Gate {
    pub(super) fn look(&self) -> Look {
        self.lab.profiles.get(self.lab.place)
    }
    pub(crate) fn convent(&self) -> bool {
        self.lab.place.convent()
    }
    pub(crate) fn reflected_light(&self) -> f32 {
        if self.lab.room.as_ref().is_some_and(|r| r.fill > 0.) {
            self.look().flames as f32 * 0.01
        } else {
            0.
        }
    }
    pub(crate) fn lit_world(&self) -> bool {
        self.lab.available()
            && !self.startup
            && !self.playing_intro()
            && !self.lab.compare
            && self.look().enabled
    }
    /// The look of the place, if it has one of its own and shows it.
    pub(super) fn own_look(&self) -> Option<&render::style::Style> {
        let style = &*self.lab.room.as_ref()?.style;
        (self.lit_world() && style.dressed()).then_some(style)
    }
    /// Whether lamps that fail or flash have to do so gently.
    pub(crate) fn gentle_flashes(&self) -> bool {
        self.lit_world() && self.lab.profiles.soft_flashes
    }
    // The control slot can change mid-round. Pair each bag with its owner’s
    // current world position before choosing the primary moving light.
    pub(super) fn carried_lights(&self) -> [Option<Lamp>; 4] {
        let mut lights = [None; 4];
        for (i, u) in self.units.iter().take(self.team()).enumerate() {
            if !self.kit_bag(i).lit {
                continue;
            }
            let [x, y, z] = u.at;
            lights[i] = Some(Lamp {
                at: [x, y, z + 2.25 * METRE],
                radius: 518.,
                power: 1.64,
                colour: [1., 0.459, 0.12],
                ..Default::default()
            });
        }
        lights
    }
    /// Less falls in a fight and nothing before a face in a conversation, and the living breathe.
    fn weather(&self, frame: &crate::scene3d::SceneFrame, room: &Interior) -> Moment {
        let folk = self.lab.folk.iter().filter_map(|body| {
            let Some(u) = self.units.iter().find(|u| u.key == body.thing) else {
                return Some(*body);
            };
            let facing = u.condition.facing;
            let turned = facing != [0., 0.];
            let facing = if turned { facing } else { body.facing };
            u.alive().then_some(atmosphere::Body { facing, ..*body })
        });
        let fight = self.phase != Phase::Explore;
        let talk = self.story.talk.is_some() || self.cinematic();
        let mut senses = self.lab.senses.borrow_mut();
        senses.moment(frame, room, [fight, talk], folk)
    }
    pub(crate) fn prepare_light(&self, frame: &mut crate::scene3d::SceneFrame) {
        frame.atmosphere = None;
        if self.lab.preview && frame.world {
            frame.clear_colour.get_or_insert([12, 11, 15]);
        }
        let Some(room) = &self.lab.room else { return };
        if !self.lit_world() {
            return;
        }
        let demo_light = self.lab.dedicated && self.lab.place.cave() && self.lab.torch;
        let abbey = matches!(self.campaign.journey.room, prague::Room::Place(29..=38));
        let mut carried = if self.lab.place.convent() || demo_light {
            [None; 4]
        } else {
            self.carried_lights()
        };
        let lit = carried.iter().any(Option::is_some);
        let held = if let Some(a) = self.ally.as_ref() {
            frame
                .dynamic_lights
                .iter()
                .find(|l| l.thing == a.key)
                .map(|l| Lamp {
                    cone: None,
                    wick: true,
                    enclosed: false,
                    at: l.pos.map(|v| v as f32),
                    power: 1.3,
                    colour: [1., 0.39, 0.11],
                    radius: 141.42,
                })
        } else if (demo_light || abbey && !lit)
            && !self.lab.place.convent()
            && !self.units.is_empty()
        {
            let at = if demo_light {
                // In the detached tour place the source just in front of the
                // selected subject so the player can light distant encounters.
                let ([x, y, z], yaw, ..) =
                    views::angle(self.lab.place, self.lab.view, self.hero().at);
                let a = yaw.to_radians();
                [
                    x + a.sin() * 1.7 * METRE,
                    y - a.cos() * 1.7 * METRE,
                    z + 1.25 * METRE,
                ]
            } else {
                let [x, y, z] = self.hero().at;
                [x, y, z + 2.25 * METRE]
            };
            Some(Lamp {
                cone: None,
                wick: false,
                enclosed: false,
                at,
                power: if abbey && !demo_light { 0.84 } else { 1.64 },
                colour: [1., 0.459, 0.12],
                radius: if abbey && !demo_light { 332. } else { 518. },
            })
        } else {
            None
        };
        let spell = if lit {
            None
        } else {
            let at = self
                .units
                .iter()
                .find(|u| u.condition.earth > 0 && u.alive() && u.engaged)
                .map(|u| u.at)
                .or_else(|| {
                    self.sites
                        .iter()
                        .find(|s| {
                            s.key == 37 && self.campaign.journey.room == prague::Room::Place(34)
                        })
                        .map(|s| s.at)
                });
            at.map(|mut pos| {
                pos[2] += 90.;
                Lamp {
                    cone: None,
                    wick: false,
                    enclosed: false,
                    at: pos,
                    power: 0.99,
                    colour: [0.54, 0.28, 1.],
                    radius: 230.,
                }
            })
        };
        let falls = self.story.castle_ms > 0 && !self.story.lens.holds();
        let reflected = if falls && self.campaign.journey.room == prague::Room::Place(73) {
            Some(Lamp {
                at: [232., -527., -220.],
                colour: [1., 0.43, 0.22],
                radius: 480.,
                power: 1.75,
                cone: None,
                wick: false,
                enclosed: false,
            })
        } else {
            self.story.bounce.map(|at| Lamp {
                at,
                radius: 224.,
                power: 0.83,
                colour: [1., 0.68, 0.45],
                cone: None,
                wick: false,
                enclosed: false,
            })
        };
        // Outside the two great changes it is there for the face the scene shows.
        let face = self.story.lens.face_light();
        let hex = if self.campaign.journey.room == prague::Room::Place(59) {
            let state = &self.campaign.journey.story.hex;
            let turning = self.story.change_ms;
            let (p, radius, power) = if turning > 0 {
                (
                    self.units
                        .iter()
                        .find(|u| u.person == Some(Person::Erik))
                        .map_or([345., 160., 704.], |u| u.at),
                    460.,
                    1.4 + (turning as f32 * 0.009).sin() * 0.48,
                )
            } else if state.chamber && !state.fled {
                ([414., 600., 740.], 800., 0.88)
            } else if state.fled && !state.journal {
                ([632., 200., 752.], 305., 0.81)
            } else {
                (
                    [-96., -1216., 0.],
                    385.,
                    if state.open() { 1.2 } else { 0.65 },
                )
            };
            Some(Lamp {
                at: [p[0], p[1], p[2] + 117.],
                power,
                colour: [0.39, 0.65, 1.],
                radius,
                cone: None,
                wick: false,
                enclosed: false,
            })
        } else {
            None
        };
        let cell = if self.campaign.journey.room == prague::Room::Place(52)
            && !self.units.is_empty()
            && distance(self.hero().at, [525., 807., 0.]) < 660.
        {
            let scene = self.story.lens.shows_lever();
            Some(Lamp {
                at: if scene {
                    [843., 330., 177.]
                } else {
                    [
                        self.hero().at[0] + 45.,
                        self.hero().at[1] - 80.,
                        self.hero().at[2] + 185.,
                    ]
                },
                radius: if scene { 435. } else { 616. },
                power: if scene { 1.46 } else { 1.83 },
                cone: None,
                wick: false,
                enclosed: false,
                colour: [1., 0.55, 0.25],
            })
        } else {
            None
        };
        let patrol = if cell.is_none()
            && matches!(self.campaign.journey.room, prague::Room::Place(49..=52))
            && !self.units.is_empty()
            && !self.cinematic()
            && spell.is_none()
            && held.is_none()
        {
            self.units
                .iter()
                .skip(self.team())
                .filter(|u| moving::patrols(u) && distance(u.at, self.hero().at) < 720.)
                .min_by_key(|u| distance(u.at, self.hero().at) as u32)
                .map(moving::lantern)
        } else {
            None
        };
        let mut moving = moving::Moving::new(&room.style);
        moving.torches(carried.iter().flatten().chain(&held));
        moving.magic(spell.iter().chain(&hex));
        match face {
            Some((at, glow)) => moving.face(at, glow.share, glow.colour),
            None => moving.scene(reflected.iter()),
        }
        moving.scene(cell.iter().filter(|_| !lit));
        moving.scripted(&frame.dynamic_lights);
        moving.spells(&frame.magic.lights);
        let hero = self.units.first().map(|u| u.at);
        if let Some(at) = hero {
            moving.presence(at);
        }
        let veils = std::mem::take(&mut frame.magic.veils);
        if !self.cinematic() {
            moving.patrols(&self.units);
        }
        atmosphere::apply(
            frame,
            room,
            self.lab.place,
            self.look(),
            spell
                .or(reflected)
                .or(held)
                .or_else(|| carried.iter_mut().find_map(Option::take))
                .or(hex)
                .or(cell)
                .or(patrol),
            self.lab.occlusion(),
        );
        let weather = self.weather(frame, room);
        if let Some(f) = &mut frame.atmosphere {
            f.carried = carried;
            f.moving = moving.done(hero.unwrap_or_default());
            f.veils = veils;
            f.finish = self.lab.finish();
            f.weather = weather;
        }
        // Read the same puzzle state as the shutters. This also restores
        // daylight on a reload without replaying the scripted sequence.
        if let prague::Room::Place(id @ 43..=45) = self.campaign.journey.room
            && let Some(f) = &mut frame.atmosphere
        {
            let t = &self.campaign.journey.story.tower;
            f.night = !(self.lab.dedicated || t.sunrise || t.glass);
            if id == 45 && t.glass {
                let beam = Lamp {
                    at: [-72., -384., 956.],
                    colour: [1., 0.79, 0.44],
                    radius: 905.,
                    power: 3.8,
                    wick: false,
                    enclosed: false,
                    cone: Some(Cone {
                        direction: [0., 0., -1.],
                        outer_cos: 0.897,
                        inner_cos: 0.966,
                        spill: 0.012,
                        gain: 2.11,
                    }),
                };
                f.event_light = Some(beam);
                let beam = atmosphere::dress(beam, "light", &f.room.style);
                f.moving.insert(0, beam);
                f.moving.truncate(render::lights::MOVING);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atmosphere::window_bounds;
    #[test]
    fn separate_panes_share_only_the_soft_glow() {
        let boxes = window_bounds(&[
            [322., 304., 244.],
            [0., 304., 144.],
            [31., 304., 190.],
            [64., 304., 272.],
            [258., 304., 180.],
        ]);
        assert_eq!(boxes, vec![[32., 208., 32., 64.], [290., 212., 32., 32.]]);
        assert!(window_bounds(&[]).is_empty());
    }
    #[test]
    fn day_and_night_review_are_private_scenarios() {
        let dusk = scene(true);
        assert_eq!(dusk.journey.room, Room::Night);
        assert_eq!(dusk.wounds, 1);
        assert_eq!(dusk.bag.count(Item::Sword), 0);
        let day = scene(false);
        assert_eq!(day.journey.room, Room::Convent);
        assert_eq!(day.wounds, 0);
        assert_eq!(day.bag.count(Item::Sword), 1);
    }
    #[test]
    fn convent_preferences_survive_separate_world_profiles() {
        let mut p: Profiles = serde_json::from_str(
            r#"{"day":{"fog":276,"exposure":117},"night":{"fog":124,"warmth":2}}"#,
        )
        .unwrap();
        let original = p.clone();
        assert_eq!(
            p.occlusion, 100,
            "R23 lighting profiles inherit full-strength AO"
        );
        assert_eq!((p.glow, p.mood, p.soft_flashes), (100, 100, true));
        for (i, &place) in STOPS.iter().enumerate() {
            if place.convent() {
                continue;
            }
            assert_eq!(p.get(place), Look::for_place(place));
            p.current(place).exposure = 90 + i as i32;
        }
        let p: Profiles = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(p.day, original.day);
        assert_eq!(p.night, original.night);
        assert_eq!(p.locations.len(), STOPS.len() - 2);
        for (i, &place) in STOPS.iter().enumerate() {
            if !place.convent() {
                assert_eq!(p.get(place).exposure, 90 + i as i32);
            }
            assert_eq!(
                views::adjacent(place, true),
                (i + STOPS.len() - 1) % STOPS.len()
            );
            assert_eq!(views::adjacent(place, false), (i + 1) % STOPS.len());
        }
    }
    #[test]
    fn lighting_preferences_round_trip_and_clamp_bad_input() {
        let mut p: Profiles = serde_json::from_str(
            r#"{"day":{"power":9999,"elevation":0,"quality":99,"enabled":false}}"#,
        )
        .unwrap();
        p.day.sanitize(Place::Convent);
        assert_eq!(p.day.power, 320);
        assert_eq!(p.day.elevation, 12);
        assert_eq!(p.day.quality, 2);
        assert!(!p.day.enabled);
        assert_eq!(p.night, Look::natural(true));
        assert_eq!(
            serde_json::from_slice::<Profiles>(&serde_json::to_vec(&p).unwrap()).unwrap(),
            p
        );
        assert_eq!(Profiles::load(None), Profiles::default());
    }
    #[test]
    fn sliders_of_the_old_light_start_over_and_keep_their_switches() {
        let old = br#"{"occlusion":70,
            "night":{"power":320,"flames":300,"quality":2,"dust":false},
            "locations":{"Silver Mines II":{"power":55,"fog":200,"enabled":false}}}"#;
        let p = Profiles::read(old);
        assert_eq!((p.occlusion, p.glow, p.mood), (70, 100, 100));
        let night = Look {
            quality: 2,
            dust: false,
            ..Look::for_place(Place::Night)
        };
        assert_eq!(p.night, night);
        let mine = Look {
            enabled: false,
            ..Look::for_place(Place::Deep)
        };
        assert_eq!(p.get(Place::Deep), mine);

        // What this version saves comes back as it was.
        let mut set = p;
        set.night.power = 140;
        set.current(Place::Deep).fog = 200;
        let bytes = serde_json::to_vec(&set).unwrap();
        assert_eq!(Profiles::read(&bytes), set);
        assert_eq!(Profiles::read(b"{ broken"), Profiles::default());
    }
}
