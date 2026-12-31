//! What the original scripts may do in this game.
//!
//! Poses, props, looks, walks, sounds, lights and camera paths happen as written. Quests, parties,
//! doors, inventories and fights follow the Gate's own rules, so those calls are left out.
use super::*;
mod deeds;
use std::fmt::Write as _;
use vtm_game::services::{
    self as sv,
    codex::{LightStyles, Materials, Weather},
};
use vtm_script::{
    natives::{
        actor::{ActorPort, EffectKey, EffectStart, Magnitude, Part},
        misc::{Loop, MiscPort, Placement, VoiceStart, level_of_percent, percent_of_level},
        thing::ThingNatives,
    },
    playback::{
        Call, World,
        class::{Class, Method},
    },
};

/// How much of a script is carried out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mode {
    /// The script only learns who is there.
    Silent,
    /// The room is being set: poses, props and lights of bystanders.
    Quiet,
    /// What goes on in the room by itself, before, during and after every scene.
    Life,
    /// A conversation or the moments around it.
    Scene,
}

/// The physics flag of a thing that does not move.
const FROZEN: i32 = 8;

#[derive(Clone, Copy, PartialEq)]
enum Deed {
    Pose,
    Place,
    Show,
    Take,
}

/// Methods the game calls. All others belong to the scripts themselves.
pub(super) fn is_event(name: &str) -> bool {
    matches!(
        name,
        "beginscene"
            | "endscene"
            | "timer"
            | "convreached"
            | "convchosen"
            | "convended"
            | "clicked"
            | "entered"
            | "exited"
            | "touched"
            | "arrived"
            | "killed"
            | "awaken"
            | "worn"
            | "pickup"
            | "used"
            | "canuse"
            | "pathended"
            | "textended"
            | "created"
            | "restored"
            | "triggered"
            | "buysellended"
    )
}

/// What a script may do when its room opens. Those that open with a cutscene, send people on
/// patrol or bring in enemies wait for their conversation instead.
pub(super) fn opening(class: &str) -> Mode {
    const WAIT: [&str; 36] = [
        "Lawmen",
        "Pedestrian",
        "Generator",
        "MysticSpawner",
        "TrapCloseRoom",
        "TrapCloseRoom2",
        "ANZK_14_1",
        "ANZK_8_4",
        "CNVT_3_1",
        "CNVT_3_3",
        "CNVT_7_1",
        "HAVN_7_4",
        "HAVN_11_1",
        "OLDT_7_1",
        "OLDT_7_4",
        "OLDT_7_7",
        "OLDT_18_1",
        "PRIN_14_1",
        "PRIN_16_1",
        "UNIV_7_7",
        "UNIV_14_1",
        "STHM_6_1",
        "TOL1_30_1",
        "TEU4_22_1",
        "UTWN_40_1",
        "WEST_28_1",
        "WEST_28_4",
        "EAST_28_4",
        "WAR1_Main",
        "VYC4_25_1",
        "SOC3_Main",
        "OTDY_4_1",
        "OTDY_6_1",
        "NQTR_11_1",
        "FLS3_Main",
        "MON1_Main",
    ];
    if life::ambient(class) || engines::is_engine(class) {
        Mode::Life
    } else if WAIT.iter().any(|w| w.eq_ignore_ascii_case(class)) {
        Mode::Silent
    } else {
        Mode::Quiet
    }
}

/// Whether a script's file name and a conversation of the Gate are the same.
pub(super) fn same_file(script: &str, file: &str) -> bool {
    let bare = |s: &str| {
        let s = s.to_ascii_lowercase();
        s.strip_suffix(".nco").map(str::to_owned).unwrap_or(s)
    };
    bare(script) == bare(file)
}

pub(super) fn things(h: &Handle) -> ThingNatives {
    ThingNatives::new(Rc::new(sv::thing::ServicesPort::from_one(Rc::new(
        h.clone(),
    ))))
}

/// Lets somebody appear or vanish at once.
pub(in crate::gate::prague::stage) fn fade(h: &Handle, id: i32, alpha: f32) {
    things(h).set_alpha(id, alpha, 0.);
}

/// Puts somebody on a mark of their own and returns the place.
pub(in crate::gate::prague::stage) fn set_on_mark(h: &Handle, id: i32, frame: i32) -> [f32; 3] {
    let things = things(h);
    set_down(&things, id, frame);
    things.get_frame_position(id, frame)
}

pub(super) fn actors(h: &Handle) -> impl ActorPort + use<> {
    sv::actor::ServicesPort(Rc::new(h.clone()))
}

/// Ends a walk where it was going.
pub(super) fn set_down(things: &ThingNatives, id: i32, frame: i32) {
    let (at, turn) = (
        things.get_frame_position(id, frame),
        things.get_frame_orientation(id, frame),
    );
    things.stop(id);
    things.set_position(id, Some(&at));
    things.set_orientation(id, Some(&turn));
}

pub(super) struct Hand<'a> {
    gate: &'a mut Gate,
    h: &'a Handle,
    mode: Mode,
    things: ThingNatives,
    /// The script being made, before it has its number.
    pub(super) script: i32,
    /// The thing that script belongs to. Most scripts ask for it while they are being made,
    /// when they are not among the room's scripts yet.
    pub(super) making: Option<usize>,
}

impl<'a> Hand<'a> {
    pub(super) fn new(gate: &'a mut Gate, h: &'a Handle, mode: Mode) -> Self {
        Self {
            gate,
            h,
            mode,
            things: things(h),
            script: 0,
            making: None,
        }
    }

    fn own(&mut self) -> &mut Originals {
        &mut self.gate.story.originals
    }

    fn actors(&self) -> impl ActorPort + use<> {
        actors(self.h)
    }

    fn sounds(&self) -> impl MiscPort + use<> {
        sv::misc::ServicesPort(Rc::new(self.h.clone()))
    }

    fn party(&self, id: i32) -> bool {
        let team = self.gate.team();
        self.gate.units[..team].iter().any(|u| u.id == id)
    }

    fn may(&self, id: i32, deed: Deed) -> bool {
        if self.mode == Mode::Silent {
            return false;
        }
        if self.gate.story.originals.spawned.contains(&id) {
            return true;
        }
        match self.mode {
            Mode::Quiet => deed == Deed::Pose && self.gate.units.iter().all(|u| u.id != id),
            Mode::Life => deed != Deed::Take && self.gate.stirs(self.h, id),
            _ => match deed {
                Deed::Pose | Deed::Place => true,
                Deed::Show => !self.party(id),
                Deed::Take => false,
            },
        }
    }

    /// A stone of the wall that the golem breaks. It hangs in the air until then.
    fn rubble(&self, id: i32) -> bool {
        self.mode != Mode::Silent
            && self.gate.campaign.journey.room == Place(21)
            && self
                .h
                .run(|r, _| {
                    let key = r.index_of(id)?;
                    let name = &r.world.things.get(key)?.tmpl;
                    Some(name.eq_ignore_ascii_case("wallgib"))
                })
                .flatten()
                .unwrap_or(false)
    }

    fn sends_away(&self, id: i32) -> bool {
        let own = &self.gate.story.originals;
        let script = usize::try_from(self.script - SCRIPT).ok();
        script
            .and_then(|i| own.cast.get(i))
            .is_some_and(|s| self.gate.sends_away(self.h, &s.class, id))
    }

    /// A door hangs in the wall and belongs to no part of the room. What comes out of it is then
    /// seen wherever the next thing is seen.
    fn make_beside(&self, at: i32, what: &str) -> i32 {
        let place = self.h.on(at, |r, k, _| {
            let t = &r.world.things[k];
            let away = |o: &&vtm_game::world::Thing| distance(o.position, t.position);
            let near = (r.world.things.iter())
                .filter(|o| o.sector.is_some())
                .min_by(|a, b| away(a).total_cmp(&away(b)))?;
            Some((t.position, t.rotation, near.sector))
        });
        let place = place.flatten();
        place.map_or(0, |(p, turn, sector)| {
            self.h.create_thing(what, p, turn, sector)
        })
    }

    /// People only leave the picture. Whether they are gone for good is the Gate's own rule, and
    /// who still travels with the company comes back into it after the scene.
    fn steps_out(&mut self, id: i32) -> bool {
        if self.mode != Mode::Scene || self.key(id).is_none() {
            return false;
        }
        if self.gate.units.iter().any(|u| u.id == id) {
            self.own().hidden.push(id);
        }
        true
    }

    /// Somebody of the story by the name in the cast list.
    fn cast_id(&self, name: &str) -> i32 {
        let person = [
            Person::Christof,
            Person::Wilhem,
            Person::Serena,
            Person::Erik,
            Person::Pink,
            Person::Lily,
            Person::Samuel,
        ]
        .into_iter()
        .find(|p| p.name().eq_ignore_ascii_case(name));
        person
            .and_then(|p| self.gate.units.iter().find(|u| u.person == Some(p)))
            .map_or_else(|| self.things.guid_from_cast_id(Some(name)), |u| u.id)
    }

    fn key(&self, id: i32) -> Option<usize> {
        self.h.run(|r, _| r.index_of(id)).flatten()
    }

    fn mark(&self, bit: i32) -> bool {
        let passing = &self.gate.story.originals.passing;
        self.mode != Mode::Scene && passing.get(&bit).copied().unwrap_or(false)
            || self.gate.campaign.told(self.gate.campaign.flag(bit))
    }

    fn set_mark(&mut self, bit: i32, on: bool) {
        if self.mode != Mode::Scene {
            self.own().passing.insert(bit, on);
            return;
        }
        let bit = self.gate.campaign.flag(bit);
        let marks = &mut self.gate.campaign.journey.story.marks;
        if on {
            marks.insert(bit);
        } else {
            marks.remove(&bit);
        }
    }

    fn left_out(&self, c: &Call<'_>) {
        if self.mode == Mode::Silent || !log::log_enabled!(log::Level::Debug) {
            return;
        }
        let mut args = String::new();
        for a in c.args {
            let _ = match a {
                Value::Text(t) => write!(args, " {t}"),
                Value::Float(f) => write!(args, " {f}"),
                Value::Array(_) => write!(args, " {:?}", a.triple()),
                a => write!(args, " {}", a.int()),
            };
        }
        let key = self.key(c.guid());
        log::debug!(
            "original: left out {}.{}{args} on {key:?} ({:?})",
            c.class,
            c.name,
            self.mode
        );
    }

    /// Reads that need no permission.
    fn read(&mut self, c: &Call<'_>) -> Option<Value> {
        let g = c.guid();
        let t = &self.things;
        let vector = |v: [f32; 3]| Value::floats(&v);
        let yes = |b: bool| Value::Int(i32::from(b));
        Some(match c.name {
            "GetPosition" => vector(t.get_position(g)),
            "GetOrientation" => vector(t.get_orientation(g)),
            "GetVelocity" => vector(t.get_velocity(g)),
            "GetFramePosition" => vector(t.get_frame_position(g, c.int(0))),
            "GetFrameOrientation" => vector(t.get_frame_orientation(g, c.int(0))),
            "FindBoneOffset" => vector(t.find_bone_offset(g, c.int(0))),
            "FindBone" => Value::Int(t.find_bone(g, c.int(0))),
            "GetNumFrames" => Value::Int(t.get_num_frames(g)),
            "GetCurFrame" => Value::Int(t.get_cur_frame(g)),
            "GetThingType" => Value::Int(t.get_thing_type(g)),
            "GetLocationNum" => Value::Int(t.get_location_num(g)),
            "GetDescriptionID" => Value::text(&t.get_description_id(g)),
            "GetName" => Value::text(&t.get_name(g)),
            "GetTemplateName" => Value::text(&t.get_template_name(g)),
            "IsMoving" => yes(t.is_moving(g)),
            "GuidFromCastID" => Value::Int(self.cast_id(c.str(0))),
            "GetActorHealth" | "GetActorMaxHealth" => Value::Int(100),
            "IsActorGuid" => yes(matches!(t.get_thing_type(c.int(0)), 0 | 7)),
            "IsPlayerGuid" => yes(self.party(c.int(0))),
            "GetClassThing" => {
                let script = if c.int(0) >= SCRIPT {
                    c.int(0)
                } else {
                    self.script
                };
                let key = self
                    .gate
                    .story
                    .originals
                    .cast
                    .get((script - SCRIPT) as usize)
                    .map(|s| s.key)
                    .or(self.making)
                    .filter(|k| *k != usize::MAX);
                Value::Int(key.and_then(|k| self.h.run(|r, _| r.guid(k))).unwrap_or(0))
            }
            "GetCurrentPlayer" => Value::Int(self.gate.player_id()),
            "GetNumPartyPlayers" => Value::Int(self.gate.team() as i32),
            "GetPartyPlayer" => {
                let player = self.gate.player_id();
                let team = &self.gate.units[..self.gate.team()];
                let rest = team.iter().map(|u| u.id).filter(|id| *id != player);
                Value::Int(
                    std::iter::once(player)
                        .chain(rest)
                        .nth(c.int(0) as usize)
                        .unwrap_or(0),
                )
            }
            "GetChronicleFlag" => yes(self.mark(c.int(0))),
            "GetWeatherEffect" => Value::text(&String::from_utf8_lossy(&Weather::weather(self.h))),
            "GetMusicName" => Value::text(&self.sounds().loop_name(Loop::Music)),
            "GetMusicVolume" => Value::Int(percent_of_level(self.sounds().loop_level(Loop::Music))),
            _ => return None,
        })
    }

    /// Calls on a thing or a person.
    fn stage(&mut self, c: &Call<'_>) -> Option<Value> {
        let g = c.guid();
        let deed = match c.name {
            "PlayMotionSetMode"
            | "PlayActorMotionSetMode"
            | "StopMotion"
            | "StopActorMotion"
            | "StopAction"
            | "StopActorAction"
            | "FreezeAnimations"
            | "UnfreezeAnimations"
            | "LookAtThing"
            | "LookAtPos"
            | "SetShell"
            | "EndShell"
            | "AttachThing"
            | "DetachThing"
            | "DetachAllThings"
            | "EnableEmitter"
            | "DisableEmitter"
            | "OverrideActorWeapon"
            | "CancelOverrideActorWeapon"
            | "EnableActorShield"
            | "EnableActorWeapon"
            | "RotatePivot"
            | "SetRotVelocity"
            | "SetFoley"
            | "AllocateFrames"
            | "SetFramePosition"
            | "SetFrameOrientation"
            | "ClearFrames"
            | "SetScale"
            | "SetOrientation"
            | "SetPhysicsFlags"
            | "ClearPhysicsFlags"
            | "AddActorEffectByLevel"
            | "AddActorEffectByValue"
            | "RemoveActorEffect" => Deed::Pose,
            "SetPosition" | "MoveToFrame" | "SetVelocity" | "Stop" | "SendActorToPos" => {
                Deed::Place
            }
            "SetAlpha" | "SetModel" | "SetRenderFlags" | "ClearRenderFlags" | "SetThingFlags"
            | "ClearThingFlags" => Deed::Show,
            "Remove" => Deed::Take,
            _ => return None,
        };
        let allowed = match c.name {
            "SetPhysicsFlags" | "ClearPhysicsFlags" => self.rubble(g) && c.int(0) == FROZEN,
            "SetVelocity" if self.rubble(g) => true,
            _ => self.may(g, deed),
        };
        if !allowed {
            if deed == Deed::Take && self.mode == Mode::Scene && self.sends_away(g) {
                return Some(Value::Int(1));
            }
            if deed == Deed::Take && self.steps_out(g) {
                self.things.set_render_flags(g, 2);
            } else {
                self.left_out(c);
            }
            return Some(Value::Null);
        }
        let v = |i: usize| c.triple(i);
        let t = &self.things;
        let done = match c.name {
            "PlayMotionSetMode" | "PlayActorMotionSetMode" => {
                return Some(Value::Int(self.pose(
                    g,
                    c.int(0),
                    c.int(1) != 0,
                    c.float(2),
                )));
            }
            "StopMotion" | "StopActorMotion" | "StopAction" | "StopActorAction" => {
                self.own().posed.remove(&g);
                let t = &self.things;
                if c.name.ends_with("Motion") {
                    t.stop_motion(g);
                } else {
                    t.stop_action(g);
                }
                true
            }
            "FreezeAnimations" => t.freeze_animations(g),
            "UnfreezeAnimations" => t.unfreeze_animations(g),
            "LookAtThing" => t.look_at_thing(g, c.int(0)),
            "LookAtPos" => t.look_at_pos(g, v(0).as_ref().map(|p| &p[..])),
            "SetPosition" => t.set_position(g, v(0).as_ref().map(|p| &p[..])),
            "SetOrientation" => t.set_orientation(g, v(0).as_ref().map(|p| &p[..])),
            "SetVelocity" => t.set_velocity(g, v(0).as_ref().map(|p| &p[..])),
            "SetRotVelocity" => t.set_rot_velocity(g, v(0).as_ref().map(|p| &p[..])),
            "SetPhysicsFlags" => t.set_physics_flags(g, FROZEN) >= 0,
            "ClearPhysicsFlags" => t.clear_physics_flags(g, FROZEN) >= 0,
            "Stop" => t.stop(g),
            "MoveToFrame" => {
                let hushed = self.gate.story.originals.hushed && self.mode != Mode::Life;
                let went = if hushed {
                    set_down(t, g, c.int(0));
                    true
                } else {
                    t.move_to_frame(g, c.int(0), c.float(1))
                };
                // Everyday life has nothing to wait for where there is no way.
                if went || self.mode != Mode::Life {
                    let walk = Walk::rail(g, c.int(0), self.mode);
                    self.own().sets_off(walk);
                }
                went
            }
            "SendActorToPos" if self.mode == Mode::Life => {
                v(0).is_some_and(|p| self.gate.strolls(self.h, g, p, c.float(1)))
            }
            "SendActorToPos" => match v(0) {
                Some(p) => self.send(g, p, c.float(1)),
                None => false,
            },
            "RotatePivot" => {
                let hushed = self.gate.story.originals.hushed;
                let seconds = if hushed {
                    0.01_f32.copysign(c.float(1))
                } else {
                    c.float(1)
                };
                let turns = t.rotate_pivot(g, c.int(0), seconds);
                if t.is_moving(g) {
                    let walk = Walk::rail(g, c.int(0), self.mode);
                    self.own().sets_off(walk);
                }
                turns
            }
            "AllocateFrames" => t.allocate_frames(g, c.int(0)),
            "ClearFrames" => t.clear_frames(g),
            "SetFramePosition" => t.set_frame_position(g, c.int(0), v(1).as_ref().map(|p| &p[..])),
            "SetFrameOrientation" => {
                t.set_frame_orientation(g, c.int(0), v(1).as_ref().map(|p| &p[..]))
            }
            "SetFoley" => {
                t.set_foley(g, Some(c.str(0)));
                true
            }
            "SetScale" => {
                match v(0) {
                    Some(s) => t.set_scale_axes(g, Some(&s), c.float(1)),
                    None => t.set_scale_uniform(g, c.float(0), c.float(1)),
                }
                true
            }
            "SetAlpha" => {
                t.set_alpha(g, c.float(0), c.float(1));
                true
            }
            "SetModel" => t.set_model(g, Some(c.str(0))),
            "SetShell" => {
                // The door of flesh asks for "red", which the game never had.
                // Its stand-in is a test picture with a large letter on it.
                let skin = match c.str(0) {
                    "red" => "redCloudShell",
                    known => known,
                };
                t.set_shell(
                    g,
                    Some(skin),
                    c.int(1),
                    c.float(2),
                    c.float(3),
                    c.float(4),
                    c.float(5),
                );
                true
            }
            "EndShell" => {
                t.end_shell(g);
                true
            }
            "AttachThing" => t.attach_thing(
                g,
                c.int(0),
                c.int(1),
                v(2).as_ref().map(|p| &p[..]),
                c.int(3),
            ),
            "DetachThing" => t.detach_thing(g, c.int(0)),
            "DetachAllThings" => t.detach_all_things(g),
            "EnableEmitter" => {
                t.enable_emitter(g);
                true
            }
            "DisableEmitter" => {
                t.disable_emitter(g);
                true
            }
            // Of the flags only fire and smoke, glow and visibility belong to the picture.
            "SetThingFlags" if c.int(0) & 32 != 0 => t.set_thing_flags(g, 32) != 0,
            "ClearThingFlags" if c.int(0) & 32 != 0 => {
                t.clear_thing_flags(g, 32);
                true
            }
            "SetRenderFlags" => t.set_render_flags(g, c.int(0) & 3) != 0,
            "ClearRenderFlags" => {
                t.clear_render_flags(g, c.int(0) & 3);
                true
            }
            "Remove" => {
                self.own().spawned.remove(&g);
                self.things.remove(g);
                true
            }
            "OverrideActorWeapon" => {
                self.actors()
                    .override_weapon(g, c.str(0), c.int(1) != 0, c.int(2) != 0);
                if let Some(k) = self.key(g) {
                    self.gate.story.players.hold(k);
                }
                true
            }
            "CancelOverrideActorWeapon" => {
                self.actors().cancel_weapon_override(g);
                if let Some(k) = self.key(g) {
                    self.gate.story.players.put_down(k);
                }
                true
            }
            "EnableActorShield" => {
                self.actors().show_part(g, Part::Shield, c.int(0) != 0);
                true
            }
            "EnableActorWeapon" => {
                self.actors().show_part(g, Part::Weapon, c.int(0) != 0);
                true
            }
            "AddActorEffectByLevel" | "AddActorEffectByValue" => {
                let magnitude = if c.name.ends_with("Level") {
                    Magnitude::Level(c.int(2))
                } else {
                    Magnitude::Value(c.float(2) as _)
                };
                let start = EffectStart {
                    name: c.str(0).to_owned(),
                    duration_ms: c.int(1),
                    magnitude,
                    creator: c.int(3),
                    flags: c.int(4),
                    iparam: c.int(5),
                    fparam: c.float(6),
                };
                return Some(Value::Int(self.actors().add_effect(g, &start)));
            }
            "RemoveActorEffect" => {
                let key = match &c.args.first() {
                    Some(Value::Text(name)) => EffectKey::Name(name.to_string()),
                    _ => EffectKey::Id(c.int(0)),
                };
                self.actors().remove_effect(g, &key)
            }
            _ => {
                self.left_out(c);
                false
            }
        };
        Some(Value::Int(i32::from(done)))
    }

    /// Sends somebody somewhere on foot. A new order replaces the old one.
    fn send(&mut self, id: i32, to: [f32; 3], speed: f32) -> bool {
        let from = self.things.get_position(id);
        let mut walk = Walk::foot(id, from, to, speed, self.mode);
        let sent = if self.gate.story.originals.hushed {
            walk.left = 0;
            true
        } else {
            self.actors().send_to_pos(id, to, speed)
        };
        if !sent {
            log::debug!("original: no way for {:?} to {to:?}", self.key(id));
            walk.left = 0;
        }
        self.own().sets_off(walk);
        sent
    }

    fn pose(&mut self, id: i32, motion: i32, base: bool, speed: f32) -> i32 {
        let scene = self.mode == Mode::Scene;
        let own = self.own();
        own.posed.insert(id);
        if scene && !own.acts.contains(&id) {
            own.acts.push(id);
        }
        self.things.play_motion_set_mode(id, motion, base, speed)
    }

    fn sound(&mut self, c: &Call<'_>) -> Option<Value> {
        let start = |hand: &Self, placement: Placement, volume: i32, flags: i32| {
            let p = hand.sounds();
            let name = c.str(1);
            if name.is_empty() {
                return 0;
            }
            let Some(sound) = p.find_sound(name, flags & 1024 != 0) else {
                log::debug!("original: no sound {name}");
                return 0;
            };
            p.make_room(sound);
            p.start_voice(
                sound,
                &VoiceStart {
                    placement,
                    level: level_of_percent(volume.clamp(0, 100)),
                    flags,
                },
            )
        };
        let place = matches!(c.name, "CreateLocal" | "CreateAtPos" | "CreateAtThing");
        if !place && !matches!(c.name, "PlayVoice" | "StartMusic" | "StopMusic" | "Stop") {
            return None;
        }
        let heard = self.mode == Mode::Scene || self.mode == Mode::Life && place;
        if !heard {
            self.left_out(c);
            return Some(Value::Null);
        }
        // Whoever skips a scene still wants the music that belongs after it.
        if self.gate.story.originals.hushed && (place || c.name == "PlayVoice") {
            return Some(Value::Null);
        }
        Some(match c.name {
            "CreateLocal" => {
                let pan = (c.int(3) as f32 / 100.).clamp(-1., 1.);
                Value::Int(start(self, Placement::Local { pan }, c.int(2), c.int(5)))
            }
            "CreateAtPos" => match c.triple(7) {
                Some(pos) => Value::Int(start(
                    self,
                    Placement::AtPos {
                        pos,
                        min_dist: c.float(2),
                        max_dist: c.float(3),
                    },
                    c.int(4),
                    c.int(6),
                )),
                None => Value::Null,
            },
            "CreateAtThing" => Value::Int(start(
                self,
                Placement::AtThing {
                    thing: c.int(7),
                    min_dist: c.float(2),
                    max_dist: c.float(3),
                },
                c.int(4),
                c.int(6),
            )),
            "PlayVoice" => {
                let level = level_of_percent(c.int(2).abs().min(100));
                let ms = self.gate.play_line(self.h, c.int(0), c.str(1), level);
                let ms = ms.unwrap_or(0);
                self.gate.bark(self.h, c.int(0), c.str(1), ms as i32);
                Value::Float((ms / 1000) as f32)
            }
            "StartMusic" => {
                let p = self.sounds();
                let mut music = (
                    c.str(0).to_owned(),
                    level_of_percent(c.int(1).clamp(0, 100)),
                );
                self.own().tune = Some(music.0.clone()).filter(|name| !name.is_empty());
                if music.0.is_empty() {
                    // The script has not seen the music of the room when the Gate has gone on
                    // with the music of a fight, and it has forgotten it when the game was
                    // loaded in the middle of the scene.
                    let before = self.own().before.take();
                    music = before.unwrap_or_else(|| self.h.scene_loop(Loop::Music));
                }
                let on = p.start_loop(Loop::Music, &music.0);
                p.set_loop_level(Loop::Music, music.1);
                Value::Int(i32::from(on))
            }
            "StopMusic" => {
                self.sounds().stop_loop(Loop::Music);
                Value::Null
            }
            _ => {
                self.sounds().stop_voice(c.guid());
                Value::Null
            }
        })
    }

    fn camera(&mut self, c: &Call<'_>) -> Value {
        if self.mode != Mode::Scene {
            return Value::Null;
        }
        if self.gate.story.originals.hushed {
            if c.name == "PlayPath" {
                self.own().path_by = Some(c.int(1)).filter(|id| *id >= SCRIPT);
            }
            return Value::Null;
        }
        match c.name {
            "PlayPath" => {
                let (name, speed) = (c.str(2).to_owned(), c.float(3));
                let length = self
                    .h
                    .run(|_, i| {
                        path::load(&i.res, &i.fs, name.as_bytes()).map_or(0., |p| p.end_time)
                    })
                    .unwrap_or(0.);
                let own = self.own();
                // The speed is in units of the path a second.
                own.path_ms = (length * 1000. / speed.max(1.)) as i32;
                own.path = Some((name, speed));
                own.path_by = Some(c.int(1)).filter(|id| *id >= SCRIPT);
                own.eye.cut();
                Value::Int(1)
            }
            // The film camera decides with these how to show the line.
            "SetupCutscene" => {
                self.own().eye.pair(c.int(1), c.int(2));
                Value::Null
            }
            "SetShot" => {
                self.own().eye.shot(c.int(1), c.int(2), c.int(3));
                Value::Null
            }
            "Release" => {
                let own = self.own();
                own.eye.cut();
                own.released = true;
                own.path = None;
                own.path_ms = 0;
                own.path_by = None;
                Value::Null
            }
            "AddFade" => {
                let (a, b, s, back) = (c.float(1), c.float(2), c.float(3), c.int(4) != 0);
                if b < a {
                    self.own().eye.dim();
                }
                Value::Int(
                    self.h
                        .camera_do(|cam| cam.add_fade(a, b, s, back) as i32)
                        .unwrap_or(0),
                )
            }
            "AddFlash" => {
                let (a, b, s, back) = (c.float(1), c.float(2), c.float(3), c.int(5) != 0);
                let colour = c.int(4) as u32;
                Value::Int(
                    self.h
                        .camera_do(|cam| cam.add_flash(a, b, s, colour, back, false) as i32)
                        .unwrap_or(0),
                )
            }
            "ClearAllEffects" => {
                self.h.camera_do(|cam| cam.clear_all_effects());
                Value::Null
            }
            _ => Value::Null,
        }
    }

    fn rest(&mut self, c: &Call<'_>) -> Value {
        match c.name {
            "SetChronicleFlag" => self.set_mark(c.int(0), true),
            "ClearChronicleFlag" => self.set_mark(c.int(0), false),
            "SetTimer" if self.mode != Mode::Silent && c.int(0) >= SCRIPT => {
                let timer = Timer {
                    script: c.int(0),
                    left: c.int(1),
                    id: c.int(2),
                    args: std::array::from_fn(|i| c.float(3 + i)),
                    mode: self.mode,
                };
                self.own().timers.push(timer);
                return Value::Int(1);
            }
            "KillTimer" => {
                let (script, id) = (c.int(0), c.int(1));
                self.own()
                    .timers
                    .retain(|t| t.script != script || t.id != id);
            }
            "KillAllTimers" => {
                let script = c.int(0);
                self.own().timers.retain(|t| t.script != script);
            }
            "CaptureThing" => {
                let script = if c.int(0) >= SCRIPT {
                    c.int(0)
                } else {
                    self.script
                };
                self.own().captures.insert((script, c.int(1)), c.int(2));
            }
            "SpawnThing" if self.mode != Mode::Silent => {
                let mut id = self.things.spawn_thing(c.guid(), Some(c.str(0)));
                if id == 0 {
                    id = self.make_beside(c.guid(), c.str(0));
                }
                if id != 0 {
                    self.own().spawned.insert(id);
                } else {
                    log::debug!("original: cannot make {}", c.str(0));
                }
                return Value::Int(id);
            }
            "MaterialSetFrame" if self.mode != Mode::Silent => {
                Materials::set_frame(self.h, c.str(0).as_bytes(), c.int(1) as u8);
            }
            "EnableLightStyle" | "DisableLightStyle" if self.mode != Mode::Silent => {
                let on = c.name.starts_with('E');
                LightStyles::set_enabled(self.h, c.int(0) as u8, on);
            }
            "TeleportPartyToConversation" if self.mode == Mode::Scene => {
                let mark = c.int(c.args.len().saturating_sub(1));
                self.gate.pose_company(self.h, Some(mark));
                self.own().mark = Some(mark);
            }
            "ExecuteConversation" if self.mode == Mode::Scene => {
                let file = c.str(2).to_owned();
                let starting = self.own().starting;
                if !starting {
                    self.own().asked = Some(file);
                }
                return Value::Int(1);
            }
            "AISetMainFlags" if self.mode == Mode::Scene => self.own().held = true,
            "ExecuteBuySell" if self.mode == Mode::Scene => self.own().counter.opened = true,
            "SetWeatherEffect" if self.mode != Mode::Silent => {
                Weather::set_weather(self.h, c.str(0).as_bytes());
            }
            "ActorActionActivate" if self.mode == Mode::Scene => {
                let press = (c.int(0), c.guid());
                self.own().pressed.push(press);
            }
            "PreloadModel" => return Value::Int(1),
            "Trigger" if self.mode != Mode::Silent => {
                let thing = c.guid();
                self.own().pulls.add(thing);
            }
            _ => self.left_out(c),
        }
        Value::Null
    }
}

impl World for Hand<'_> {
    fn call(&mut self, c: &Call<'_>) -> Value {
        if let Some(v) = self.read(c) {
            return v;
        }
        if c.class == "CodexSound" {
            return self.sound(c).unwrap_or(Value::Null);
        }
        if c.class == "CodexCamera" {
            return self.camera(c);
        }
        if let Some(v) = self.deed(c).or_else(|| self.stage(c)) {
            return v;
        }
        self.rest(c)
    }

    fn passes(&mut self, class: &Class, method: &Method) -> bool {
        // A conversation begins only when the Gate's own story has come to it.
        let Some(file) = cast::opens(class, method) else {
            return false;
        };
        let wanted = self.gate.story.originals.current.map(|(_, f)| f);
        if self.gate.story.originals.starting && wanted.is_some_and(|w| same_file(&file, w)) {
            return false;
        }
        if self.mode == Mode::Scene {
            self.own().asked = Some(file);
        }
        true
    }
}
