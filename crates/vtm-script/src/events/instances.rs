//! The engine's records of script instances and captures,
//! without the Java side.
//!
//! * Instance ids: a process-wide counter starting at 1; a new instance takes the counter's value and the
//!   counter advances; 0 is never used and a value still held by a live instance is skipped. The counter is saved and
//!   restored; restored instances take their stored ids (an id in use is taken over).
//! * Captures: per thing, the capturing instances with their values, newest capture first. Capturing again only
//!   replaces the value. A capture ends with the thing, with the capturing instance or by release.
//! * Chronicle scripts: free instances in chronicle order.

use std::collections::{BTreeMap, HashMap};

use crate::bridge::{Guid, InstanceId};

/// A constructor argument as stored by the scene file or the save. The declared parameter type decides how it
/// becomes a Java argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Stored {
    Int(i32),
    Float(f32),
    Text(String),
    /// A thing reference, already resolved to the guid of the referenced thing; `None` for the "none" index.
    Thing(Option<Guid>),
}

/// What made an instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A scripted scene thing or a thing created while a location runs.
    Thing,
    /// A chronicle `script` line.
    Chronicle,
    /// An effect's script.
    Effect,
    /// A discipline's script.
    Discipline,
    /// `Codex.Spawn`.
    Spawn,
}

/// One script instance (without its Java object).
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub id: InstanceId,
    /// Script class name (as looked up in the class path).
    pub class: String,
    pub origin: Origin,
    /// The bound thing, `None` for a free instance.
    pub thing: Option<Guid>,
    /// Constructor arguments as stored (thing arguments as guids once formed, §4.3).
    pub args: Vec<Stored>,
}

/// Instances, captures and chronicle slots.
#[derive(Clone, Debug)]
pub struct Registry {
    next_id: InstanceId,
    live: BTreeMap<InstanceId, Instance>,
    /// Thing → its own (bound) script instance.
    bound: HashMap<Guid, InstanceId>,
    /// Thing → capturers with their values, newest first.
    captures: HashMap<Guid, Vec<(InstanceId, i32)>>,
    chronicle: Vec<InstanceId>,
}

impl Default for Registry {
    fn default() -> Registry {
        Registry {
            next_id: 1,
            live: BTreeMap::new(),
            bound: HashMap::new(),
            captures: HashMap::new(),
            chronicle: Vec::new(),
        }
    }
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// The id counter (stored in saves, §4.1).
    pub fn counter(&self) -> InstanceId {
        self.next_id
    }

    /// Restore the id counter from a save.
    pub fn set_counter(&mut self, next: InstanceId) {
        self.next_id = next.max(1);
    }

    /// Take the next free id: the counter's value, skipping 0 and ids held by live instances.
    pub fn take_id(&mut self) -> InstanceId {
        loop {
            let id = self.next_id;
            // Ids are positive: after the largest one the counter goes on at 1.
            self.next_id = if id < 1 {
                1
            } else {
                id.checked_add(1).unwrap_or(1)
            };
            if id > 0 && !self.live.contains_key(&id) {
                return id;
            }
        }
    }

    /// Record a new instance with a fresh id.
    pub fn insert(&mut self, class: &str, origin: Origin, thing: Option<Guid>) -> InstanceId {
        let id = self.take_id();
        self.insert_with_id(id, class, origin, thing);
        id
    }

    /// Record an instance with a given id (a restored one, §7.5); an instance holding that id is removed first.
    /// Returns the instance that was displaced, if any.
    pub fn insert_with_id(
        &mut self,
        id: InstanceId,
        class: &str,
        origin: Origin,
        thing: Option<Guid>,
    ) -> Option<Instance> {
        let displaced = self.remove(id);
        if let Some(t) = thing {
            self.bind_thing(id, t);
        }
        self.live.insert(
            id,
            Instance {
                id,
                class: class.to_owned(),
                origin,
                thing,
                args: Vec::new(),
            },
        );
        if origin == Origin::Chronicle {
            self.chronicle.push(id);
        }
        displaced
    }

    fn bind_thing(&mut self, id: InstanceId, thing: Guid) {
        self.bound.insert(thing, id);
    }

    /// Bind an existing instance to a thing (effect scripts are bound after their constructor, §3.4).
    pub fn bind(&mut self, id: InstanceId, thing: Guid) -> bool {
        let Some(inst) = self.live.get_mut(&id) else {
            return false;
        };
        inst.thing = Some(thing);
        if inst.origin == Origin::Thing {
            self.bind_thing(id, thing);
        }
        true
    }

    /// Remove an instance: its record, its binding, its own captures and its chronicle slot. The caller
    /// removes its timers and Java object.
    pub fn remove(&mut self, id: InstanceId) -> Option<Instance> {
        let inst = self.live.remove(&id)?;
        if let Some(t) = inst.thing
            && self.bound.get(&t) == Some(&id)
        {
            self.bound.remove(&t);
        }
        for list in self.captures.values_mut() {
            list.retain(|&(c, _)| c != id);
        }
        self.captures.retain(|_, l| !l.is_empty());
        self.chronicle.retain(|&c| c != id);
        Some(inst)
    }

    pub fn get(&self, id: InstanceId) -> Option<&Instance> {
        self.live.get(&id)
    }

    pub fn get_mut(&mut self, id: InstanceId) -> Option<&mut Instance> {
        self.live.get_mut(&id)
    }

    pub fn exists(&self, id: InstanceId) -> bool {
        self.live.contains_key(&id)
    }

    /// Live instances in id order.
    pub fn iter(&self) -> impl Iterator<Item = &Instance> {
        self.live.values()
    }

    /// The thing's own script instance.
    pub fn own_script(&self, thing: Guid) -> Option<InstanceId> {
        self.bound.get(&thing).copied()
    }

    /// The chronicle scripts in chronicle order.
    pub fn chronicle(&self) -> &[InstanceId] {
        &self.chronicle
    }

    /// `CaptureThing` once the caller checked that instance and thing exist: a new capture goes first, a
    /// repeated one only replaces the value.
    pub fn capture(&mut self, id: InstanceId, thing: Guid, value: i32) {
        let list = self.captures.entry(thing).or_default();
        if let Some(c) = list.iter_mut().find(|(c, _)| *c == id) {
            c.1 = value;
        } else {
            list.insert(0, (id, value));
        }
    }

    /// `ReleaseThing`: `false` when there was no such capture.
    pub fn release(&mut self, id: InstanceId, thing: Guid) -> bool {
        let Some(list) = self.captures.get_mut(&thing) else {
            return false;
        };
        let before = list.len();
        list.retain(|&(c, _)| c != id);
        let removed = list.len() != before;
        if list.is_empty() {
            self.captures.remove(&thing);
        }
        removed
    }

    /// The thing's capturers with their values, newest capture first.
    pub fn capturers(&self, thing: Guid) -> Vec<(InstanceId, i32)> {
        self.captures.get(&thing).cloned().unwrap_or_default()
    }

    /// Replace the thing's capture list (a load, §6.2), keeping the entries whose instance exists.
    pub fn set_capturers(&mut self, thing: Guid, list: &[(InstanceId, i32)]) {
        let list: Vec<(InstanceId, i32)> = list
            .iter()
            .copied()
            .filter(|(c, _)| self.exists(*c))
            .collect();
        if list.is_empty() {
            self.captures.remove(&thing);
        } else {
            self.captures.insert(thing, list);
        }
    }

    /// The thing is destroyed: its capture list is dropped, then its own script instance (if any) is removed and
    /// returned.
    pub fn thing_destroyed(&mut self, thing: Guid) -> Option<Instance> {
        self.captures.remove(&thing);
        let id = self.bound.get(&thing).copied()?;
        self.remove(id)
    }
}
