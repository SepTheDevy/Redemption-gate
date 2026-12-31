//! Whoever speaks moves like someone who speaks, and the others listen. The
//! original engine does this in every conversation: MOTION_TALK for the one with
//! the line, MOTION_LISTEN for the rest, open hands in place of fists. A scripted
//! gesture runs over these motions and comes back to them.
use super::*;
use vtm_game::anim::player::{ClipOptions, LayerId};
use vtm_game::rpg::conversation::{ConvWorld, MOTION_LISTEN, MOTION_SPEED, MOTION_STAND};
use vtm_game::rpg::conversation::{MOTION_TALK, hands};

mod heads;
pub(super) mod moves;
mod names;
mod play;
mod poses;
pub(in crate::gate) use play::Play;

/// A listener turns to a speaker who stands further to the side than this. The
/// head does the rest.
const TURNED_AWAY: f32 = 72.;
/// The two who talk to each other stand straighter, once and in later lines.
const FACING: [f32; 2] = [3., 22.];
/// People this close to the talk take part in it.
const COMPANY: f32 = 520.;

/// Somebody with a part in the talk.
#[derive(Clone, Copy)]
struct Part {
    id: i32,
    key: usize,
    party: bool,
}

#[derive(Default)]
pub(in crate::gate) struct Players {
    cast: Vec<Part>,
    speaking: Option<i32>,
    /// Things that show what they hold, although weapons are away in a talk.
    holding: Vec<usize>,
    /// The pose the log was last told of, by thing.
    told: std::collections::BTreeMap<usize, String>,
}

impl Players {
    /// A scene gave this thing something to hold.
    pub(super) fn hold(&mut self, key: usize) {
        if !self.holding.contains(&key) {
            self.holding.push(key);
        }
    }
    /// The thing is taken from their hands again.
    pub(super) fn put_down(&mut self, key: usize) {
        self.holding.retain(|k| *k != key);
    }
    pub(in crate::gate) fn holds(&self, key: usize) -> bool {
        self.holding.contains(&key)
    }
    fn keys(&self) -> Vec<usize> {
        self.cast.iter().map(|p| p.key).collect()
    }
    fn id(&self, key: usize) -> Option<i32> {
        self.cast.iter().find(|p| p.key == key).map(|p| p.id)
    }
    fn plays(&self, key: usize) -> bool {
        self.id(key).is_some()
    }
}

/// The pose of a person who does not simply stand in this room.
pub(super) fn own_pose(room: Room, key: usize) -> Option<&'static str> {
    Some(match (room, key) {
        (Place(52), 363) => "special2",
        (Place(54), 40) | (Place(48), 61 | 62) | (Place(45), 110) => "special1",
        // Luther lies on his machine. The line of the talk chooses the pose.
        (Place(45), 116) => "special3",
        _ => return None,
    })
}

/// How far `at` is from the middle of a view along `yaw`, in degrees.
fn beside(from: Pos, forward: [f32; 2], at: Pos) -> f32 {
    let (x, y) = (at[0] - from[0], at[1] - from[1]);
    let long = x.hypot(y) * forward[0].hypot(forward[1]);
    if long < 1. {
        return 0.;
    }
    ((x * forward[0] + y * forward[1]) / long)
        .clamp(-1., 1.)
        .acos()
        .to_degrees()
}

fn listen(h: &Handle, id: i32) {
    let motion = if h.has_motion(id, MOTION_LISTEN) {
        MOTION_LISTEN
    } else {
        MOTION_STAND
    };
    ConvWorld::play_motion(h, id, motion, MOTION_SPEED);
    borrow_calm(h, id);
}

/// What still plays when a listener has only just been told to listen: the clip that should
/// have come next is missing. This happens to Count Orsi.
const TALKS_ON: &str = "erik_talk.nad";

/// Some people were never given a calm way to stand. Erik's own list lets him listen in his
/// fighting stance, as the clip that was made for it is missing from the game. They borrow
/// the clip of somebody with the same skeleton.
const BORROWED: &[(&str, &str)] = &[("Erik_Stand", LISTENS), ("TK_Stand", LISTENS)];
const LISTENS: &str = "pink_listen.nad";

/// The clip that stands in for a fighting stance.
fn calmer(stance: &[u8]) -> Option<&'static str> {
    BORROWED.iter().find_map(|&(start, clip)| {
        let head = stance.get(..start.len())?;
        head.eq_ignore_ascii_case(start.as_bytes()).then_some(clip)
    })
}

/// Puts somebody at ease whose own list has nothing but a fighting stance.
fn borrow_calm(h: &Handle, id: i32) {
    let mut st = h.st();
    let st = &mut *st;
    let (Some(r), Some(clips), Some(mut rng)) =
        (st.running.as_mut(), st.clips.as_mut(), st.rand.clone())
    else {
        return;
    };
    let Some(a) = r.index_of(id).and_then(|key| r.anims[key].as_mut()) else {
        return;
    };
    let Some(now) = a.player.layer(LayerId::Base).map(|l| l.clip.name.clone()) else {
        return;
    };
    let talks_on = now.eq_ignore_ascii_case(TALKS_ON.as_bytes());
    let Some(clip) = calmer(&now).or(talks_on.then_some(LISTENS)) else {
        return;
    };
    match clips.get(clip.as_bytes()) {
        Ok(file) => {
            a.player
                .start(LayerId::Base, file, 30., ClipOptions::NONE, &mut rng);
        }
        Err(_) => log::warn!("No clip {clip} for a calm stance"),
    }
}

/// The models of the main people have a second pair of hands with fingers.
fn open_hands(h: &Handle, key: usize, body: Option<&[u8]>) {
    h.run(|r, i| {
        let Some(model) = body
            .map(<[u8]>::to_vec)
            .or_else(|| r.world.things[key].model.clone())
        else {
            return;
        };
        let name = hands::variant_name(&model, None);
        if r.assets.model(i, &name).is_some() {
            r.hands.insert(key, name);
        }
    });
}

impl Gate {
    /// Gives `key` a part in the talk. The dead and the seated keep their pose.
    fn join(&mut self, h: &Handle, key: usize) -> Option<i32> {
        if own_pose(self.campaign.journey.room, key).is_some() {
            return None;
        }
        let team = self.team();
        let member = self.units[..team].iter().position(|u| u.key == key);
        if self.units.iter().any(|u| u.key == key && !u.alive()) {
            return None;
        }
        let id = h
            .run(|r, _| (r.gone.get(key) == Some(&false)).then(|| r.guid(key)))
            .flatten()?;
        if self.story.players.cast.iter().any(|p| p.id == id) {
            return Some(id);
        }
        self.story.players.cast.push(Part {
            id,
            key,
            party: member.is_some(),
        });
        let body = member.map(|i| {
            if i == HERO {
                self.body()
            } else {
                self.campaign
                    .company_model(self.campaign.party.others[i - 1].person)
            }
        });
        open_hands(h, key, body);
        listen(h, id);
        play::stagger(h, key);
        Some(id)
    }

    /// Two people of a talk turn to each other, if they do not see each other well.
    pub(super) fn face_pair(&self, h: &Handle, actor: usize, listener: usize) {
        let room = self.campaign.journey.room;
        let limit = FACING[usize::from(self.story.acts.begun)];
        for (key, to) in [(actor, listener), (listener, actor)] {
            // Who lies or leans on something stays there.
            if own_pose(room, key).is_some() || self.scripted(h, key) {
                continue;
            }
            let turn = h.run(|r, _| {
                let at = r.world.things[to].position;
                let off = moves::spot(r, key)
                    .map_or(180., |s| moves::turn(s.yaw, moves::towards(s.at, at)));
                // One man sits at his desk with the back to his guests, and stays so.
                (off.abs() > limit && !r.built_backwards(key)).then(|| (r.guid(key), at))
            });
            if let Some((id, at)) = turn.flatten() {
                CombatWorld::face(h, id, at);
            }
        }
    }

    /// The one with the line speaks, everybody near turns to them and listens.
    pub(super) fn act_line(&mut self, h: &Handle, actor: usize, listener: usize) {
        let speaker = self.join(h, actor);
        if listener != actor {
            self.join(h, listener);
        }
        let Some(at) = h.run(|r, _| r.world.things[actor].position) else {
            return;
        };
        for i in 0..self.team() {
            let u = &self.units[i];
            let (key, id) = (u.key, u.id);
            let here = h.run(|r, _| r.world.things[key].position).unwrap_or(u.at);
            if key == actor || key == listener || distance(here, at) > COMPANY {
                continue;
            }
            if self.join(h, key).is_none() || self.scripted(h, key) {
                continue;
            }
            let away = h.run(|r, _| {
                let t = &r.world.things[key];
                beside(t.position, [t.rotation[1][0], t.rotation[1][1]], at)
            });
            if away.is_some_and(|a| a > TURNED_AWAY) {
                CombatWorld::face(h, id, at);
            }
        }
        if self.story.players.speaking == speaker {
            return;
        }
        self.fall_silent(h);
        if let Some(id) = speaker
            && h.has_motion(id, MOTION_TALK)
        {
            ConvWorld::play_motion(h, id, MOTION_TALK, MOTION_SPEED);
            self.story.players.speaking = Some(id);
        }
    }

    /// A pause or a choice. The last speaker waits for the answer.
    pub(super) fn fall_silent(&mut self, h: &Handle) {
        if let Some(id) = self.story.players.speaking.take() {
            listen(h, id);
        }
    }

    /// The talk is over and everyone stands as before. The company stays at ease
    /// until the picture is dark, as another part of the scene may follow.
    pub(super) fn end_acting(&mut self, h: &Handle) {
        self.settle_scene(h);
        let on = self.story.lens.open();
        let players = std::mem::take(&mut self.story.players);
        for Part { id, key, party } in players.cast {
            if party {
                Animation::stop_action(h, id);
            }
            if party && on {
                listen(h, id);
                let relaxed = &mut self.story.acts.relaxed;
                if !relaxed.contains(&(id, key)) {
                    relaxed.push((id, key));
                }
                continue;
            }
            h.run(|r, _| {
                r.hands.remove(&key);
                if let Some(a) = r.anims[key].as_mut() {
                    a.player.fade_pace = 1.;
                }
            });
            if party {
                world::stand(h, id);
            } else {
                h.return_to_idle(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fighting_stance_without_a_calm_one_of_its_own_borrows_one() {
        assert_eq!(calmer(b"erik_standunarmed.nad"), Some("pink_listen.nad"));
        assert_eq!(calmer(b"TK_Stand2HSword.nad"), Some("pink_listen.nad"));
        // Talking, walking and what is calm already stay as they are.
        for own in ["erik_talk.nad", "Erik_WalkUnarmed.nad", "pink_listen.nad"] {
            assert_eq!(calmer(own.as_bytes()), None);
        }
        assert_eq!(calmer(b"TK"), None);
    }

    #[test]
    fn a_listener_turns_only_when_the_speaker_is_not_in_sight() {
        let here = [0.; 3];
        assert!(beside(here, [0., 1.], [0., 90., 0.]) < 0.1);
        assert!((beside(here, [0., 1.], [90., 0., 0.]) - 90.).abs() < 0.1);
        assert!((beside(here, [0., 1.], [0., -90., 0.]) - 180.).abs() < 0.1);
        // The same place has no direction.
        assert_eq!(beside(here, [0., 1.], here), 0.);
    }

    #[test]
    fn people_with_a_pose_of_their_own_keep_it() {
        assert_eq!(own_pose(Place(54), 40), Some("special1"));
        assert_eq!(own_pose(Place(54), 43), None);
        assert_eq!(own_pose(Place(91), 48), None);
    }

    #[test]
    fn a_prop_is_shown_only_in_the_hands_that_got_one() {
        let mut p = Players::default();
        p.hold(4);
        p.hold(4);
        assert!(p.holds(4) && !p.holds(5));
        assert_eq!(p.holding.len(), 1);
    }

    #[test]
    #[ignore = "requires local Prague data in VTM_DATA"]
    fn every_borrowed_gesture_fits_its_skeleton() {
        use vtm_formats::archive::Resource;
        use vtm_game::anim::clip::read_resource;
        use vtm_game::rpg::conversation::performance::gestures;
        let root = std::env::var_os("VTM_DATA").unwrap();
        let game = Install::open(std::path::Path::new(&root)).unwrap();
        let mut wrong = vec![];
        for (bones, clip) in gestures::all() {
            let file = format!("{}.nad", clip.name);
            let bytes = read_resource(
                &game.fs,
                &game.res,
                &Resource::KeyframeAnim(file.as_bytes()),
            );
            let Some(nad) = bytes.and_then(|b| vtm_formats::nad::parse(&b).ok()) else {
                wrong.push(format!("{file} is missing"));
                continue;
            };
            let last = nad.nad.tracks.iter().map(|t| t.bone as usize).max();
            let long = nad.nad.duration;
            if last.is_none_or(|b| b >= bones)
                || long + 0.5 < f32::from(clip.to)
                || clip.from >= clip.to
            {
                wrong.push(format!(
                    "{file}: bone {last:?} of {bones}, {long} frames, {clip:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_part_is_found_by_the_body_that_plays_it() {
        let mut p = Players::default();
        p.cast.push(Part {
            id: 7001,
            key: 12,
            party: true,
        });
        assert_eq!(p.id(12), Some(7001));
        assert!(p.plays(12) && !p.plays(13));
        assert_eq!(p.keys(), [12]);
    }
}
