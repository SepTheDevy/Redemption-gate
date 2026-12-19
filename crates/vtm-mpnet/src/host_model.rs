//! A model of a host's world in play ([`ModelHost`], a [`HostPlayWorld`]) for the tests of the host's side of a started
//! game (engine to engine, fuzz, the replay of the original client's frames): locations with record counts and
//! entrances, built with the host's id counter (the level scene's records from the counter, one id for the location
//! scene's base, then its records: the numbering observed in `sync model` §4.3), things with a location, a
//! place, a team and a name, players placed at their entrances, walks to a clicked point (a plain start, then a
//! guaranteed stop at the next [`ModelHost::step`]), revivals, removals; and seeded answers (the messages building a
//! joiner causes, the snapshots and the messages after an entry) for a replay whose world-dependent fields come from
//! the recording. Every call the session makes is logged ([`Call`]).

use std::collections::{BTreeMap, VecDeque};

use crate::msg::{DisciplineEntry, JoinRequest};
use crate::packet::Msg;
use crate::play_msg::{
    ActionRequest, Create, Field, Place, Placement, Revival, Walk, Word, action, sector_word, ty,
};
use crate::session::{BuiltPlayer, HostPlayWorld, HostWorld, Out, PlaceRecord, Request, To};

/// The host bit of thing ids.
pub const HOST_BIT: u32 = 0x4000_0000;

/// A location of the model chronicle.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelLocation {
    /// The scene name as the host holds it (`null` for none).
    pub scene: Vec<u8>,
    pub level_records: usize,
    pub location_records: Option<usize>,
    /// (entry, party member) → (sector index, pose: three axes then the position).
    pub entrances: BTreeMap<(i32, u32), (u32, [f32; 12])>,
    /// Built: the two id bases and the scene ids.
    pub built: Option<Built>,
}

/// A built location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    pub bases: (u32, u32),
    pub ids: (Vec<u32>, Option<Vec<u32>>),
}

/// A thing of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelThing {
    pub template: Vec<u8>,
    pub location: Option<u32>,
    pub sector: u32,
    pub position: [f32; 3],
    pub angles: [f32; 3],
    pub team: u8,
    pub actor: bool,
    pub player: bool,
    pub name: Vec<u8>,
    pub dead: bool,
    /// Spawned in play (described by `0x03` in a snapshot).
    pub spawned: bool,
}

impl ModelThing {
    pub fn actor(template: &[u8], name: &[u8]) -> Self {
        ModelThing {
            template: template.to_vec(),
            location: None,
            sector: 0,
            position: [0.0; 3],
            angles: [0.0; 3],
            team: 0,
            actor: true,
            player: false,
            name: name.to_vec(),
            dead: false,
            spawned: false,
        }
    }
}

/// A call of the session into the model.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Built(u32),
    Freed(u32),
    Placed {
        slot: u8,
        thing: u32,
        location: u32,
    },
    Entered {
        slot: u8,
        thing: u32,
        location: u32,
        first: bool,
    },
    Travels {
        slot: u8,
        thing: u32,
        from: Option<u32>,
        to: PlaceRecord,
    },
    HostEnters(PlaceRecord),
    Action {
        slot: u8,
        request: ActionRequest,
    },
    Request {
        slot: u8,
        player: u32,
        request: Request,
    },
    Revived {
        slot: u8,
        thing: u32,
    },
    Removed {
        slot: u8,
        thing: u32,
    },
    Disciplines {
        slot: u8,
        count: usize,
    },
}

/// The model world.
#[derive(Debug, Clone, Default)]
pub struct ModelHost {
    pub templates: Vec<Vec<u8>>,
    pub locations: Vec<ModelLocation>,
    pub revive: (u32, i32),
    /// The host's id counter (the next id is the counter's value with [`HOST_BIT`]).
    pub counter: u32,
    pub things: BTreeMap<u32, ModelThing>,
    pub host_player: u32,
    /// The character the host's user controls (0: its own player).
    pub controlled: u32,
    pub out: Vec<Out>,
    pub calls: Vec<Call>,
    /// Seeded: the messages building each joiner causes, in join order.
    pub join_messages: VecDeque<Vec<Msg>>,
    /// Seeded: the snapshot (points 3 … 5) of each entry in order; when empty, the model's own (`0x03` for the
    /// spawned things of the location).
    pub snapshots: VecDeque<Vec<Msg>>,
    /// Seeded: the messages each placement causes (the scripts' and the same frame's), in entry order.
    pub entered_outs: VecDeque<Vec<Out>>,
    /// Seeded: the next-id answer for a location not yet resident (when it differs from the counter's).
    pub predicted: VecDeque<u32>,
    /// Walk stops due at the next step: (thing, target).
    pub walking: Vec<(u32, [f32; 3])>,
    pub walk_speed: f32,
    /// A replay's world: the action requests are only logged (the walks they cause are the recording's).
    pub scripted: bool,
    /// Seeded: the bases and ids a location gets when it is built (instead of the counter's).
    pub on_build: BTreeMap<u32, Built>,
    /// The held-things message `0x0e` of a player, by its thing.
    pub held: BTreeMap<u32, Msg>,
}

impl ModelHost {
    pub fn new(host_player: u32, counter: u32) -> Self {
        ModelHost {
            host_player,
            counter,
            walk_speed: 250.0,
            ..Default::default()
        }
    }

    /// A new id from the host's counter.
    pub fn alloc(&mut self) -> u32 {
        let id = self.counter | HOST_BIT;
        self.counter += 1;
        id
    }

    /// Queues a message of the game (as its systems would).
    pub fn emit(&mut self, to: To, msg: Msg, guaranteed: bool) {
        self.apply(&msg);
        self.out.push(Out::new(to, msg, guaranteed));
    }

    /// Keeps the model's places in step with the walks and places it sends.
    fn apply(&mut self, m: &Msg) {
        match m.ty {
            ty::WALK => {
                if let Some(w) = Walk::decode(&m.body)
                    && w.flags == Walk::STOP
                    && let Some(t) = self.things.get_mut(&w.id)
                {
                    t.position = w.target;
                }
            }
            ty::PLACE => {
                if let Some(p) = Place::decode(&m.body)
                    && let Some(t) = self.things.get_mut(&p.id)
                {
                    t.position = p.position;
                    t.angles = p.angles;
                    t.sector = p.sector & 0xffff;
                }
            }
            _ => {}
        }
    }

    /// One frame of the model: the walks started arrive (their guaranteed stops).
    pub fn step(&mut self) {
        for (id, target) in std::mem::take(&mut self.walking) {
            let Some(l) = self.things.get(&id).and_then(|t| t.location) else {
                continue;
            };
            let m = Walk {
                id,
                target,
                speed: self.walk_speed,
                flags: Walk::STOP,
                move_action: 1,
            }
            .msg();
            self.emit(To::Location(Some(l)), m, true);
        }
    }

    fn controlled_now(&self) -> u32 {
        if self.controlled != 0 {
            self.controlled
        } else {
            self.host_player
        }
    }

    fn put(
        &mut self,
        thing: u32,
        location: u32,
        slot_member: u32,
        entry: i32,
    ) -> Option<Placement> {
        let loc = self.locations.get(location as usize)?;
        loc.built.as_ref()?;
        let (sector, pose) = loc
            .entrances
            .get(&(entry, slot_member))
            .or_else(|| loc.entrances.get(&(entry, 2)))
            .copied()?;
        let t = self.things.get_mut(&thing)?;
        t.location = Some(location);
        t.sector = sector;
        t.position = [pose[9], pose[10], pose[11]];
        Some(Placement {
            thing,
            word: 1,
            location,
            sector: sector_word(location, sector),
            pose,
        })
    }
}

impl HostWorld for ModelHost {
    fn has_template(&mut self, template: &[u8]) -> bool {
        self.templates.iter().any(|t| t == template)
    }

    fn build_player(&mut self, _slot: u8, request: &JoinRequest, team: u8) -> Option<BuiltPlayer> {
        let thing = self.alloc();
        let mut t = ModelThing::actor(&request.template, &request.name);
        t.team = team;
        t.player = true;
        self.things.insert(thing, t);
        Some(BuiltPlayer {
            thing,
            actor_type: request.actor_type.min(3),
            before_reply: self.join_messages.pop_front().unwrap_or_default(),
            items: Vec::new(),
        })
    }

    fn remove_player(&mut self, slot: u8, thing: u32) {
        self.calls.push(Call::Removed { slot, thing });
        if let Some(t) = self.things.remove(&thing)
            && let Some(l) = t.location
        {
            self.out.push(Out::new(
                To::Location(Some(l)),
                Word::new(ty::REMOVE, thing).msg(),
                true,
            ));
        }
    }

    fn held_things(&mut self, _slot: u8, thing: u32) -> Option<Msg> {
        self.held.get(&thing).cloned()
    }

    fn disciplines(&mut self, slot: u8, _thing: u32, entries: &[DisciplineEntry]) {
        self.calls.push(Call::Disciplines {
            slot,
            count: entries.len(),
        });
    }
}

impl HostPlayWorld for ModelHost {
    fn location_count(&mut self) -> u32 {
        self.locations.len() as u32
    }

    fn revive_place(&mut self) -> (u32, i32) {
        self.revive
    }

    fn is_resident(&mut self, location: u32) -> bool {
        self.locations
            .get(location as usize)
            .is_some_and(|l| l.built.is_some())
    }

    fn build_location(&mut self, location: u32) -> bool {
        if let Some(b) = self.on_build.remove(&location)
            && let Some(l) = self.locations.get_mut(location as usize)
        {
            l.built = Some(b);
            self.calls.push(Call::Built(location));
            return true;
        }
        let Some((n0, n1)) = self
            .locations
            .get(location as usize)
            .map(|l| (l.level_records, l.location_records))
        else {
            return false;
        };
        let level: Vec<u32> = (0..n0).map(|_| self.alloc()).collect();
        let first = level.first().copied().unwrap_or(self.counter | HOST_BIT);
        let (base1, ids1) = match n1 {
            Some(n) => {
                let base = self.alloc();
                (base, Some((0..n).map(|_| self.alloc()).collect()))
            }
            None => (0, None),
        };
        self.locations[location as usize].built = Some(Built {
            bases: (first, base1),
            ids: (level, ids1),
        });
        self.calls.push(Call::Built(location));
        true
    }

    fn free_location(&mut self, location: u32) {
        if let Some(l) = self.locations.get_mut(location as usize) {
            l.built = None;
        }
        self.things
            .retain(|_, t| t.player || t.location != Some(location));
        self.calls.push(Call::Freed(location));
    }

    fn scene_name(&mut self, location: u32) -> Vec<u8> {
        self.locations
            .get(location as usize)
            .map_or_else(|| b"null".to_vec(), |l| l.scene.clone())
    }

    fn scene_bases(&mut self, location: u32) -> (u32, u32) {
        self.locations
            .get(location as usize)
            .and_then(|l| l.built.as_ref())
            .map_or((0, 0), |b| b.bases)
    }

    fn next_thing_id(&mut self) -> u32 {
        self.predicted
            .pop_front()
            .unwrap_or(self.counter | HOST_BIT)
    }

    fn scene_ids(&mut self, location: u32) -> (Vec<u32>, Option<Vec<u32>>) {
        self.locations
            .get(location as usize)
            .and_then(|l| l.built.as_ref())
            .map_or((Vec::new(), None), |b| b.ids.clone())
    }

    fn snapshot(&mut self, location: u32, _slot: u8) -> Vec<Msg> {
        if let Some(s) = self.snapshots.pop_front() {
            return s;
        }
        self.things
            .iter()
            .filter(|(_, t)| t.spawned && t.location == Some(location))
            .map(|(&id, t)| {
                Create {
                    template: Field::of(&t.template),
                    position: t.position,
                    angles: t.angles,
                    location: location as u16,
                    sector: t.sector as u16,
                    id,
                    extra: None,
                }
                .msg()
            })
            .collect()
    }

    fn place_of(&mut self, thing: u32) -> Option<Place> {
        let t = self.things.get(&thing)?;
        Some(Place {
            id: thing,
            sector: t.location.map_or(0, |l| sector_word(l, t.sector)),
            position: t.position,
            angles: t.angles,
        })
    }

    fn position(&mut self, thing: u32) -> Option<(u32, [f32; 3])> {
        let t = self.things.get(&thing)?;
        Some((t.location?, t.position))
    }

    fn team(&mut self, thing: u32) -> u8 {
        self.things.get(&thing).map_or(0, |t| t.team)
    }

    fn character_name(&mut self, thing: u32) -> Option<Vec<u8>> {
        self.things
            .get(&thing)
            .filter(|t| t.actor)
            .map(|t| t.name.clone())
    }

    fn is_actor(&mut self, thing: u32) -> bool {
        self.things.get(&thing).is_some_and(|t| t.actor)
    }

    fn host_controlled(&mut self) -> u32 {
        self.controlled_now()
    }

    fn place_player(&mut self, slot: u8, thing: u32, record: &PlaceRecord) -> Option<Placement> {
        let p = self.put(thing, record.location, u32::from(slot) + 1, record.entry)?;
        self.calls.push(Call::Placed {
            slot,
            thing,
            location: record.location,
        });
        Some(p)
    }

    fn player_entered(&mut self, slot: u8, thing: u32, location: u32, first: bool) {
        self.calls.push(Call::Entered {
            slot,
            thing,
            location,
            first,
        });
        if let Some(outs) = self.entered_outs.pop_front() {
            for o in outs {
                self.emit(o.to, o.msg, o.guaranteed);
            }
        }
    }

    fn player_travels(&mut self, slot: u8, thing: u32, from: Option<u32>, to: &PlaceRecord) {
        self.calls.push(Call::Travels {
            slot,
            thing,
            from,
            to: *to,
        });
        self.walking.retain(|(id, _)| *id != thing);
        if slot != 0
            && let Some(t) = self.things.get_mut(&thing)
        {
            t.location = None;
        }
    }

    fn host_enters(&mut self, record: &PlaceRecord) {
        self.calls.push(Call::HostEnters(*record));
        let hp = self.host_player;
        if self.put(hp, record.location, 1, record.entry).is_none()
            && let Some(t) = self.things.get_mut(&hp)
        {
            t.location = Some(record.location);
        }
    }

    fn action(&mut self, slot: u8, request: &ActionRequest) {
        self.calls.push(Call::Action {
            slot,
            request: *request,
        });
        if self.scripted || request.action != action::MOVE {
            return;
        }
        let Some(l) = self.things.get(&request.actor).and_then(|t| t.location) else {
            return;
        };
        let m = Walk {
            id: request.actor,
            target: request.point,
            speed: self.walk_speed,
            flags: 0,
            move_action: 0,
        }
        .msg();
        self.emit(To::Location(Some(l)), m, false);
        self.walking.push((request.actor, request.point));
    }

    fn request(&mut self, slot: u8, player: u32, request: Request) {
        self.calls.push(Call::Request {
            slot,
            player,
            request,
        });
    }

    fn revive_player(&mut self, slot: u8, thing: u32) -> bool {
        let Some(t) = self.things.get_mut(&thing).filter(|t| t.dead) else {
            return false;
        };
        t.dead = false;
        self.calls.push(Call::Revived { slot, thing });
        let m = Revival {
            actor: thing,
            health_share: 1.0,
            blood_share: 1.0,
        }
        .msg();
        self.emit(To::All, m, true);
        true
    }

    fn describe(&mut self, slot: u8, thing: u32) -> Vec<Msg> {
        let _ = slot;
        let Some(t) = self.things.get(&thing) else {
            return Vec::new();
        };
        let Some(l) = t.location else {
            return Vec::new();
        };
        vec![
            Create {
                template: Field::of(&t.template),
                position: t.position,
                angles: t.angles,
                location: l as u16,
                sector: t.sector as u16,
                id: thing,
                extra: None,
            }
            .msg(),
        ]
    }

    fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }
}
