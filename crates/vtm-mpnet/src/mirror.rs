//! A model of a client's world in play: the locations it holds and their things, kept by the receiver rules of
//! `sync model`, `messages thing`, `messages rpg` and `session` part 2
//! — what a client knows of the game without drawing it. The engine's tests use it as the client's world (the replay
//! of the original host's frames, the engine-to-engine sessions), and a game can use it as the record of what the
//! host described.
//!
//! Scene things are made from the scenes' record counts that a [`SceneSource`] gives, with the ids of the location
//! message's bases; walks are kept as their targets (the motion itself is the game's).

use std::collections::{BTreeMap, BTreeSet};

use crate::msg::{EffectEnd, EffectStart};
use crate::packet::Msg;
use crate::play_msg::{
    self as pm, Action, Create, Damage, Death, Location, Place, Placement, Revival, SceneIds,
    State, Walk, Wear, Word, ty,
};
use crate::session::ClientWorld;

/// The record counts of a location's two scenes: the level scene's and the location scene's
/// (0 when the location has none). `None`: the location is unknown (it cannot be built).
pub trait SceneSource {
    fn records(&mut self, location: u32, scene: &[u8]) -> Option<(usize, usize)>;
}

impl<F: FnMut(u32, &[u8]) -> Option<(usize, usize)>> SceneSource for F {
    fn records(&mut self, location: u32, scene: &[u8]) -> Option<(usize, usize)> {
        self(location, scene)
    }
}

/// Where a thing came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Record `record` of scene list `list` (0 level, 1 location) of a location.
    Scene { list: u16, record: usize },
    /// Made by a create message `0x03` (spawned in play).
    Spawned,
    /// A slot's player.
    Player { slot: u8 },
}

/// One thing of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct MThing {
    pub id: u32,
    pub origin: Origin,
    pub template: Vec<u8>,
    /// The location it stands in; `None` = in no location (a player outside the world).
    pub location: Option<u32>,
    pub sector: u32,
    pub position: [f32; 3],
    pub angles: [f32; 3],
    /// The point a walk goes to and its speed, until the walk stops.
    pub walking: Option<([f32; 3], f32)>,
    /// The last state `0x04`.
    pub state: Option<State>,
    /// The current action number (`0x1f`, the move byte of `0x09`).
    pub action: u32,
    /// The effects by their host ids.
    pub effects: BTreeMap<u32, Vec<u8>>,
    pub dead: bool,
    pub removed: bool,
}

impl MThing {
    fn new(id: u32, origin: Origin, template: &[u8], location: Option<u32>) -> MThing {
        MThing {
            id,
            origin,
            template: template.to_vec(),
            location,
            sector: 0,
            position: [0.0; 3],
            angles: [0.0; 3],
            walking: None,
            state: None,
            action: 0,
            effects: BTreeMap::new(),
            dead: false,
            removed: false,
        }
    }
}

/// The scenes of a location the model holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeldLocation {
    pub scene: Vec<u8>,
    /// Per list (0 level, 1 location): the thing id of each record (0 = none).
    pub records: [Vec<u32>; 2],
}

/// The client's world model.
pub struct MirrorWorld {
    source: Box<dyn SceneSource>,
    /// The thing-id counter of the client's own things (ids without the host bit, `sync model` §4.1).
    next_own: u32,
    pub things: BTreeMap<u32, MThing>,
    pub held: BTreeMap<u32, HeldLocation>,
    pub current: Option<u32>,
    /// Every applied event, as a line (for tests and the replay's report).
    pub log: Vec<String>,
    /// The own player's sheet as the host last sent it.
    pub sheet: Option<pm::SheetIn>,
    pub worn: Vec<Wear>,
    /// Chat motions asked for: (speaker, motion).
    pub motions: Vec<(u32, Option<u32>)>,
    /// Ids of messages the model ignored by a receiver rule (an unknown id, a location not held).
    pub ignored: Vec<(u8, u32)>,
}

impl MirrorWorld {
    pub fn new(source: impl SceneSource + 'static) -> MirrorWorld {
        MirrorWorld {
            source: Box::new(source),
            next_own: 1,
            things: BTreeMap::new(),
            held: BTreeMap::new(),
            current: None,
            log: Vec::new(),
            sheet: None,
            worn: Vec::new(),
            motions: Vec::new(),
            ignored: Vec::new(),
        }
    }

    /// The things standing in location `l` (not removed).
    pub fn in_location(&self, l: u32) -> Vec<&MThing> {
        self.things
            .values()
            .filter(|t| t.location == Some(l) && !t.removed)
            .collect()
    }

    fn own_id(&mut self) -> u32 {
        let id = self.next_own;
        self.next_own += 1;
        id
    }

    /// `sync model` §4.2: a thing that holds an id the host gives to another is renumbered from the own counter.
    fn make_room(&mut self, id: u32) {
        if let Some(mut t) = self.things.remove(&id) {
            let new = self.own_id();
            t.id = new;
            for h in self.held.values_mut() {
                for list in &mut h.records {
                    for r in list.iter_mut() {
                        if *r == id {
                            *r = new;
                        }
                    }
                }
            }
            self.things.insert(new, t);
        }
    }

    fn held_location(&self, sector_word: u32) -> Option<u32> {
        let l = sector_word >> 16;
        self.held.contains_key(&l).then_some(l)
    }

    /// Builds a location's scene things with the bases. The level scene's records take
    /// `level_base + i`. The location scene's records take `location_base + 1 + i`; with a location-scene base of 0
    /// (a location the host had still to build) they are numbered after the level scene with one id between, as the
    /// host numbered them (VERIFICATION Q2690, O `mp2s_play`: `SorvenaCottage` level 0x4000003a … 0x40000047,
    /// location scene 0x40000049). With a level-scene base of 0 every record takes an id of the own counter.
    fn build(&mut self, l: &Location) {
        let scene = l.scene.text();
        let Some((n0, n1)) = self.source.records(l.location, &scene) else {
            self.log.push(format!("build {} unknown", l.location));
            return;
        };
        let mut held = HeldLocation {
            scene,
            records: [Vec::new(), Vec::new()],
        };
        let base1 = if l.location_base != 0 {
            l.location_base.wrapping_add(1)
        } else {
            l.level_base.wrapping_add(n0 as u32).wrapping_add(1)
        };
        // A level-scene base of 0 (a location the host restored from its world file, `session` §18.1 rev 8,
        // Q2440): the records take ids of the client's own counter until the snapshot's list gives them the host's.
        let own = l.level_base == 0;
        for (list, (n, base)) in [(n0, l.level_base), (n1, base1)].into_iter().enumerate() {
            for record in 0..n {
                let id = if own {
                    self.own_id()
                } else {
                    base.wrapping_add(record as u32)
                };
                self.make_room(id);
                let origin = Origin::Scene {
                    list: list as u16,
                    record,
                };
                self.things
                    .insert(id, MThing::new(id, origin, b"", Some(l.location)));
                held.records[list].push(id);
            }
        }
        self.log.push(format!(
            "build {} records {n0}+{n1} ids {:#x} {:#x}",
            l.location, l.level_base, base1
        ));
        self.held.insert(l.location, held);
    }

    fn known(&mut self, ty: u8, id: u32) -> bool {
        let ok = self.things.get(&id).is_some_and(|t| !t.removed);
        if !ok {
            self.ignored.push((ty, id));
        }
        ok
    }
}

impl ClientWorld for MirrorWorld {
    fn add_player(&mut self, slot: u8, thing: u32, template: &[u8], _own: bool) {
        self.make_room(thing);
        self.things.insert(
            thing,
            MThing::new(thing, Origin::Player { slot }, template, None),
        );
        self.log.push(format!("player {slot} {thing:#x}"));
    }

    fn enter_location(&mut self, l: &Location, players: &[u32]) {
        if !self.held.contains_key(&l.location) {
            self.build(l);
        } else if let Some(h) = self.held.get_mut(&l.location) {
            let s = l.scene.text();
            if !h.scene.eq_ignore_ascii_case(&s) {
                h.scene = s;
            }
        }
        self.current = Some(l.location);
        for p in players {
            if let Some(t) = self.things.get_mut(p) {
                t.location = None;
                t.walking = None;
            }
        }
        // Every thing of that world that is not a scene thing goes (the snapshot creates them again).
        let gone: Vec<u32> = self
            .things
            .values()
            .filter(|t| t.location == Some(l.location) && t.origin == Origin::Spawned)
            .map(|t| t.id)
            .collect();
        for id in gone {
            self.things.remove(&id);
        }
        self.log.push(format!("enter {} {}", l.location, l.entry));
    }

    fn drop_player(&mut self, thing: u32) {
        if let Some(t) = self.things.get_mut(&thing) {
            t.location = None;
            t.walking = None;
            t.action = 0;
            self.log.push(format!("drop {thing:#x}"));
        }
    }

    fn place_player(&mut self, p: &Placement) -> bool {
        if !self.held.contains_key(&p.location) || p.sector >> 16 != p.location {
            self.ignored.push((ty::PLACEMENT, p.thing));
            return false;
        }
        let Some(t) = self.things.get_mut(&p.thing) else {
            self.ignored.push((ty::PLACEMENT, p.thing));
            return false;
        };
        t.location = Some(p.location);
        t.sector = p.sector;
        t.position = p.position();
        t.walking = None;
        self.log.push(format!(
            "placed {:#x} {} {:?}",
            p.thing,
            p.sector & 0xffff,
            p.position()
        ));
        true
    }

    fn scene_ids(&mut self, s: &SceneIds) {
        let Some(l) = self.current else { return };
        let list = usize::from(s.list.min(1));
        let Some(records) = self.held.get(&l).map(|h| h.records[list].clone()) else {
            return;
        };
        let mut changed = 0;
        for (i, id) in s.ids.iter().enumerate() {
            let r = usize::from(s.start) + i;
            let Some(&local) = records.get(r) else { break };
            if *id == local {
                continue;
            }
            changed += 1;
            if *id == 0 {
                if let Some(t) = self.things.get_mut(&local)
                    && !matches!(t.origin, Origin::Player { .. })
                {
                    t.removed = true;
                }
                continue;
            }
            if let Some(mut t) = self.things.remove(&local) {
                self.make_room(*id);
                t.id = *id;
                self.things.insert(*id, t);
            }
            if let Some(h) = self.held.get_mut(&l) {
                h.records[list][r] = *id;
            }
        }
        self.log.push(format!(
            "scene ids {} {} n {} renumbered {changed}",
            s.list,
            s.start,
            s.ids.len()
        ));
    }

    fn apply(&mut self, m: &Msg) {
        match m.ty {
            ty::CREATE => {
                let Some(c) = Create::decode(&m.body) else {
                    return;
                };
                let l = u32::from(c.location);
                if !self.held.contains_key(&l) {
                    self.ignored.push((m.ty, c.id));
                    return;
                }
                self.make_room(c.id);
                let mut t = MThing::new(c.id, Origin::Spawned, &c.template.text(), Some(l));
                t.sector = pm::sector_word(l, u32::from(c.sector));
                t.position = c.position;
                t.angles = c.angles;
                self.things.insert(c.id, t);
                self.log.push(format!(
                    "create {:#x} {}",
                    c.id,
                    String::from_utf8_lossy(&c.template.text())
                ));
            }
            ty::STATE => {
                let Some(s) = State::decode(&m.body) else {
                    return;
                };
                if self.known(m.ty, s.id)
                    && let Some(t) = self.things.get_mut(&s.id)
                {
                    t.state = Some(s);
                }
            }
            ty::WALK => {
                let Some(w) = Walk::decode(&m.body) else {
                    return;
                };
                if !self.known(m.ty, w.id) {
                    return;
                }
                let Some(t) = self.things.get_mut(&w.id) else {
                    return;
                };
                if t.location.is_none() {
                    return;
                }
                if w.move_action != 0 {
                    t.action = pm::action::MOVE;
                }
                if w.flags == Walk::STOP {
                    // §7.2: within 0.1 the walk stops where the copy is; otherwise it walks on to the point.
                    t.position = w.target;
                    t.walking = None;
                } else {
                    t.walking = Some((w.target, w.speed));
                }
            }
            ty::REMOVE => {
                if let Some(w) = Word::decode(ty::REMOVE, &m.body)
                    && self.known(m.ty, w.value)
                    && let Some(t) = self.things.get_mut(&w.value)
                {
                    t.removed = true;
                    self.log.push(format!("remove {:#x}", w.value));
                }
            }
            ty::PLACE => {
                let Some(p) = Place::decode(&m.body) else {
                    return;
                };
                if !self.known(m.ty, p.id) {
                    return;
                }
                let Some(l) = self.held_location(p.sector) else {
                    self.ignored.push((m.ty, p.id));
                    return;
                };
                if let Some(t) = self.things.get_mut(&p.id) {
                    t.location = Some(l);
                    t.sector = p.sector;
                    t.position = p.position;
                    t.angles = p.angles;
                    t.walking = None;
                }
            }
            ty::ACTION => {
                if let Some(a) = Action::decode(&m.body)
                    && self.known(m.ty, a.actor)
                    && let Some(t) = self.things.get_mut(&a.actor)
                {
                    t.action = a.action;
                }
            }
            0x19 => {
                if let Some(e) = EffectStart::decode(&m.body)
                    && self.known(m.ty, e.thing)
                    && let Some(t) = self.things.get_mut(&e.thing)
                {
                    t.effects.insert(e.id, e.effect);
                }
            }
            0x1a => {
                if let Some(e) = EffectEnd::decode(&m.body)
                    && let Some(t) = self.things.get_mut(&e.thing)
                    && t.effects.remove(&e.id).is_none()
                {
                    self.ignored.push((m.ty, e.id));
                }
            }
            ty::REVIVAL => {
                if let Some(r) = Revival::decode(&m.body)
                    && self.known(m.ty, r.actor)
                    && let Some(t) = self.things.get_mut(&r.actor)
                {
                    t.dead = false;
                }
            }
            ty::DEATH => {
                if let Some(d) = Death::decode(&m.body)
                    && self.known(m.ty, d.victim)
                    && let Some(t) = self.things.get_mut(&d.victim)
                {
                    t.dead = true;
                }
            }
            ty::DAMAGE => {
                if let Some(d) = Damage::decode(&m.body) {
                    let _ = self.known(m.ty, d.victim);
                }
            }
            ty::SHEET => self.sheet = pm::SheetIn::decode(&m.body),
            ty::WEAR => {
                if let Some(w) = Wear::decode(&m.body) {
                    self.worn
                        .retain(|x| !(x.actor == w.actor && x.place == w.place));
                    self.worn.push(w);
                }
            }
            _ => {}
        }
    }

    fn character_name(&mut self, thing: u32) -> Option<Vec<u8>> {
        self.things
            .get(&thing)
            .filter(|t| !t.removed)
            .map(|t| t.template.clone())
    }

    fn worn_items(&mut self, own: u32) -> Vec<Wear> {
        self.worn
            .iter()
            .filter(|w| w.actor == own)
            .copied()
            .collect()
    }

    fn chat_motion(&mut self, speaker: u32, motion: Option<u32>) {
        self.motions.push((speaker, motion));
    }
}

/// The ids of the things of a held location, sorted (for comparing two worlds).
pub fn ids_of(things: &[&MThing]) -> BTreeSet<u32> {
    things.iter().map(|t| t.id).collect()
}
