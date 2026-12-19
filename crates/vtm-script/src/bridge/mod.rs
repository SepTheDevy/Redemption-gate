//! The bridge between the script host and the rest of the engine.
//!
//! * [`ScriptWorld`]: what the host needs from the world (thing lookup, the location's world list in entry order,
//!   the player), so that the host can be driven by a fake world until the engine's world is wired in;
//! * [`java`]: the Java-visible handles: the `guid` field of `Codex`, `CodexThing` objects, script objects;
//! * [`natives`]: the `Codex` natives that the contract defines and the host implements (timers, captures, the bound
//!   thing, `Spawn`, the chronicle scripts);
//! * [`record`]: placeholders that record every native call with its receiver (the test-mode report of jvm_host §8.3
//!   rule 3, and the natives stream before the natives exist).

pub mod java;
pub mod natives;
pub mod record;

/// A thing guid as scripts see it: positive for a thing, 0 for none.
pub type Guid = i32;

/// A script instance id as scripts see it in the field `guid` of their object: positive, unique among the live
/// instances, a number space separate from thing guids.
pub type InstanceId = i32;

/// What the script host needs to know about the world. The engine's world implements it (m5-int); tests use a fake.
pub trait ScriptWorld {
    /// Whether a thing with this guid exists. 0 never names a thing.
    fn thing_exists(&self, guid: Guid) -> bool;

    /// Whether the thing is in the current location's world (§8.2: a due timer of an instance bound to a thing outside
    /// it is dropped).
    fn in_location(&self, guid: Guid) -> bool;

    /// The things of the location's world in order of entry, the oldest first. Broadcasts visit them in
    /// reverse.
    fn entry_order(&self) -> Vec<Guid>;

    /// The player's guid, 0 without a player (`beginscene`, §9).
    fn player(&self) -> Guid;

    /// A network game's host: whether the thing stands in another live location of the host
    /// than the current one, so that a due timer of an instance bound to it waits for that location's own update
    /// instead of being dropped. Never in single player.
    fn waits_elsewhere(&self, _guid: Guid) -> bool {
        false
    }
}
