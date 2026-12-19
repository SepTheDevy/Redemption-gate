//! The script host: script instances, construction, callback lookup and delivery,
//! the frame order of callbacks, timers, scene begin and end, save and load, and errors.
//!
//! * [`catalogue`]: the 42 callbacks of §9 with descriptor, recipient rule and result use;
//! * [`instances`]: instance ids, instance records, captures and chronicle slots;
//! * [`timers`]: the timer queue;
//! * [`host`]: [`ScriptHost`], the Java side: classes, objects, constructors, delivery;
//! * this module: [`Event`] (one event with its recipients and arguments) and the frame groups of §7.1.

pub mod catalogue;
pub mod host;
pub mod instances;
pub mod timers;

pub use catalogue::{Callback, Rule};
pub use host::{Delivered, SavedInstance, SavedScripts, ScriptHost};
pub use instances::{Origin, Stored};
pub use timers::SavedTimer;

use crate::bridge::{Guid, InstanceId};

/// A Java argument of a callback.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Int(i32),
    Float(f32),
    Bool(bool),
    /// A new Java string for every call.
    Str(String),
}

/// Who an event goes to; the recipients follow from the callback's rule.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// One instance: the timer's, the save's, an effect's or discipline's, or an activity's owner.
    Instance(InstanceId),
    /// A thing: its own script, then its capturers (`thing+cap`; `created` goes to the own script only).
    Thing(Guid),
    /// The bound scripts of the world's things, in broadcast order.
    World,
    /// [`Target::World`], then the chronicle scripts.
    WorldChron,
    /// The chronicle scripts in chronicle order.
    Chron,
    /// `textended`: the owner, then the reader's capturers except the owner.
    Text { owner: InstanceId, reader: Guid },
    /// `hit`: the weapon's and the owner's scripts and capturers, with the quirk of §6.4 item 2.
    Hit { weapon: Guid, owner: Guid },
    /// `actorcast`: the actor's script and capturers, with the quirk of §6.4 item 3.
    ActorCast { actor: Guid },
}

/// One event: the callback, its recipients and its arguments in Java declaration order **without** the capture value,
/// which delivery appends where the rule has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub callback: Callback,
    pub target: Target,
    pub args: Vec<Arg>,
}

/// The groups of callbacks inside a game frame, in delivery order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Events of the world's things (movement, actions, AI, regions, items, effects).
    A,
    /// Camera path end.
    B,
    /// Due timers.
    C,
    /// Conversation progress.
    D,
    /// Screens and requests settled later in the frame (shop, text, video, scene end and begin).
    E,
}

fn ints(v: &[i32]) -> Vec<Arg> {
    v.iter().copied().map(Arg::Int).collect()
}

impl Event {
    fn new(callback: Callback, target: Target, args: Vec<Arg>) -> Event {
        Event {
            callback,
            target,
            args,
        }
    }

    /// The frame group of the event.
    pub fn group(&self) -> Group {
        match self.callback {
            Callback::PathEnded => Group::B,
            Callback::Timer => Group::C,
            Callback::ConvReached | Callback::ConvChosen | Callback::ConvEnded => Group::D,
            Callback::BuySellEnded
            | Callback::TextEnded
            | Callback::VideoEnded
            | Callback::BeginScene
            | Callback::EndScene => Group::E,
            _ => Group::A,
        }
    }

    // ---- thing+cap events; the thing is the first argument.

    /// `clicked(thing, clicker, cap)`.
    pub fn clicked(thing: Guid, clicker: Guid) -> Event {
        Event::new(
            Callback::Clicked,
            Target::Thing(thing),
            ints(&[thing, clicker]),
        )
    }
    /// `touched(thing, toucher, cap)`.
    pub fn touched(thing: Guid, toucher: Guid) -> Event {
        Event::new(
            Callback::Touched,
            Target::Thing(thing),
            ints(&[thing, toucher]),
        )
    }
    /// `arrived(thing, frame, cap)`.
    pub fn arrived(thing: Guid, frame: i32) -> Event {
        Event::new(
            Callback::Arrived,
            Target::Thing(thing),
            ints(&[thing, frame]),
        )
    }
    /// `entered(region, thing, cap)`.
    pub fn entered(region: Guid, thing: Guid) -> Event {
        Event::new(
            Callback::Entered,
            Target::Thing(region),
            ints(&[region, thing]),
        )
    }
    /// `exited(region, thing, cap)`.
    pub fn exited(region: Guid, thing: Guid) -> Event {
        Event::new(
            Callback::Exited,
            Target::Thing(region),
            ints(&[region, thing]),
        )
    }
    /// `killed(thing, killer or 0, cap)`.
    pub fn killed(thing: Guid, killer: Guid) -> Event {
        Event::new(
            Callback::Killed,
            Target::Thing(thing),
            ints(&[thing, killer]),
        )
    }
    /// `awaken(actor, cause or 0, cap)`.
    pub fn awaken(actor: Guid, cause: Guid) -> Event {
        Event::new(
            Callback::Awaken,
            Target::Thing(actor),
            ints(&[actor, cause]),
        )
    }
    /// `triggered(thing, triggerer, trigger id, p0..p3, cap)`: only when the thing has its own script.
    pub fn triggered(thing: Guid, triggerer: Guid, id: i32, p: [f32; 4]) -> Event {
        let mut args = ints(&[thing, triggerer, id]);
        args.extend(p.into_iter().map(Arg::Float));
        Event::new(Callback::Triggered, Target::Thing(thing), args)
    }
    /// `pickup(item, picker, cap)`, veto.
    pub fn pickup(item: Guid, picker: Guid) -> Event {
        Event::new(Callback::Pickup, Target::Thing(item), ints(&[item, picker]))
    }
    /// `canuse(item, actor, cap)`, veto.
    pub fn canuse(item: Guid, actor: Guid) -> Event {
        Event::new(Callback::CanUse, Target::Thing(item), ints(&[item, actor]))
    }
    /// `worn(item, wearer, cap)`.
    pub fn worn(item: Guid, wearer: Guid) -> Event {
        Event::new(Callback::Worn, Target::Thing(item), ints(&[item, wearer]))
    }
    /// `unworn(item, wearer, cap)`, veto, with the capture quirk of §6.4 item 1.
    pub fn unworn(item: Guid, wearer: Guid) -> Event {
        Event::new(Callback::Unworn, Target::Thing(item), ints(&[item, wearer]))
    }
    /// `used(item, user, cap)`, veto.
    pub fn used(item: Guid, user: Guid) -> Event {
        Event::new(Callback::Used, Target::Thing(item), ints(&[item, user]))
    }
    /// `actorfeed(feeder, victim, stage, cap)` to the script and capturers of `actor`.
    pub fn actorfeed(actor: Guid, feeder: Guid, victim: Guid, stage: i32) -> Event {
        Event::new(
            Callback::ActorFeed,
            Target::Thing(actor),
            ints(&[feeder, victim, stage]),
        )
    }
    /// `actorunstill(actor, cap)`.
    pub fn actorunstill(actor: Guid) -> Event {
        Event::new(Callback::ActorUnstill, Target::Thing(actor), ints(&[actor]))
    }
    /// `created(thing)` to the thing's own script only.
    pub fn created(thing: Guid) -> Event {
        Event::new(Callback::Created, Target::Thing(thing), ints(&[thing]))
    }
    /// `hit(owner, damaged, damage, cap)`.
    pub fn hit(weapon: Guid, owner: Guid, damaged: Guid, damage: f32) -> Event {
        Event::new(
            Callback::Hit,
            Target::Hit { weapon, owner },
            vec![Arg::Int(owner), Arg::Int(damaged), Arg::Float(damage)],
        )
    }
    /// `actorcast(caster, discipline name, level, cast count, cap)`.
    pub fn actorcast(caster: Guid, name: &str, level: i32, count: i32) -> Event {
        Event::new(
            Callback::ActorCast,
            Target::ActorCast { actor: caster },
            vec![
                Arg::Int(caster),
                Arg::Str(name.to_owned()),
                Arg::Int(level),
                Arg::Int(count),
            ],
        )
    }

    // ---- broadcasts.

    /// `beginscene(player, 0)` to world+chron.
    pub fn beginscene(player: Guid) -> Event {
        Event::new(Callback::BeginScene, Target::WorldChron, ints(&[player, 0]))
    }
    /// `endscene(0, 0, exit index or -1)` to world+chron.
    pub fn endscene(exit: i32) -> Event {
        Event::new(Callback::EndScene, Target::WorldChron, ints(&[0, 0, exit]))
    }
    /// `weatherchanged()` to world+chron.
    pub fn weatherchanged() -> Event {
        Event::new(Callback::WeatherChanged, Target::WorldChron, Vec::new())
    }
    /// `exitstatechanged()` to the world.
    pub fn exitstatechanged() -> Event {
        Event::new(Callback::ExitStateChanged, Target::World, Vec::new())
    }
    /// `joined(client)` to world+chron (multiplayer only).
    pub fn joined(client: Guid) -> Event {
        Event::new(Callback::Joined, Target::WorldChron, ints(&[client]))
    }
    /// `advance(scene, subscene)` to the chronicle scripts.
    pub fn advance(scene: i32, subscene: i32) -> Event {
        Event::new(Callback::Advance, Target::Chron, ints(&[scene, subscene]))
    }

    // ---- one instance (own, effect, discipline, owner rules).

    /// `timer(key, p0..p3)` to its instance.
    pub fn timer(instance: InstanceId, key: i32, p: [f32; 4]) -> Event {
        let mut args = vec![Arg::Int(key)];
        args.extend(p.into_iter().map(Arg::Float));
        Event::new(Callback::Timer, Target::Instance(instance), args)
    }
    /// `effectstarted(actor, effect id, creator, duration)` to the effect's script.
    pub fn effectstarted(
        effect: InstanceId,
        actor: Guid,
        id: i32,
        creator: Guid,
        duration: i32,
    ) -> Event {
        Event::new(
            Callback::EffectStarted,
            Target::Instance(effect),
            ints(&[actor, id, creator, duration]),
        )
    }
    /// `effectended(actor, effect id, creator, reason)` to the effect's script.
    pub fn effectended(
        effect: InstanceId,
        actor: Guid,
        id: i32,
        creator: Guid,
        reason: i32,
    ) -> Event {
        Event::new(
            Callback::EffectEnded,
            Target::Instance(effect),
            ints(&[actor, id, creator, reason]),
        )
    }
    /// `cancast(level, caster, target or 0, x, y, z, has-position)` to the discipline's script, veto.
    pub fn cancast(
        discipline: InstanceId,
        level: i32,
        caster: Guid,
        target: Guid,
        pos: Option<[f32; 3]>,
    ) -> Event {
        let p = pos.unwrap_or([0.0; 3]);
        Event::new(
            Callback::CanCast,
            Target::Instance(discipline),
            vec![
                Arg::Int(level),
                Arg::Int(caster),
                Arg::Int(target),
                Arg::Float(p[0]),
                Arg::Float(p[1]),
                Arg::Float(p[2]),
                Arg::Bool(pos.is_some()),
            ],
        )
    }
    /// `cast(level, caster, target)` (thing target).
    pub fn cast_thing(discipline: InstanceId, level: i32, caster: Guid, target: Guid) -> Event {
        Event::new(
            Callback::CastThing,
            Target::Instance(discipline),
            ints(&[level, caster, target]),
        )
    }
    /// `cast(level, caster)` (self / untargeted).
    pub fn cast_self(discipline: InstanceId, level: i32, caster: Guid) -> Event {
        Event::new(
            Callback::CastSelf,
            Target::Instance(discipline),
            ints(&[level, caster]),
        )
    }
    /// `cast(level, caster, x, y, z)` (ground target).
    pub fn cast_ground(discipline: InstanceId, level: i32, caster: Guid, pos: [f32; 3]) -> Event {
        Event::new(
            Callback::CastGround,
            Target::Instance(discipline),
            vec![
                Arg::Int(level),
                Arg::Int(caster),
                Arg::Float(pos[0]),
                Arg::Float(pos[1]),
                Arg::Float(pos[2]),
            ],
        )
    }
    /// `convreached(starter, event, line, duration ms, speaker)` to the conversation owner.
    pub fn convreached(
        owner: InstanceId,
        starter: Guid,
        event: i32,
        line: i32,
        ms: i32,
        speaker: Guid,
    ) -> Event {
        Event::new(
            Callback::ConvReached,
            Target::Instance(owner),
            ints(&[starter, event, line, ms, speaker]),
        )
    }
    /// `convchosen(starter, event, chosen line, duration ms, speaker)` to the conversation owner.
    pub fn convchosen(
        owner: InstanceId,
        starter: Guid,
        event: i32,
        line: i32,
        ms: i32,
        speaker: Guid,
    ) -> Event {
        Event::new(
            Callback::ConvChosen,
            Target::Instance(owner),
            ints(&[starter, event, line, ms, speaker]),
        )
    }
    /// `convended(starter, aborted, return value)` to the conversation owner.
    pub fn convended(owner: InstanceId, starter: Guid, aborted: bool, ret: i32) -> Event {
        Event::new(
            Callback::ConvEnded,
            Target::Instance(owner),
            vec![Arg::Int(starter), Arg::Bool(aborted), Arg::Int(ret)],
        )
    }
    /// `buysellended(aborted)` to the shop owner.
    pub fn buysellended(owner: InstanceId, aborted: bool) -> Event {
        Event::new(
            Callback::BuySellEnded,
            Target::Instance(owner),
            vec![Arg::Bool(aborted)],
        )
    }
    /// `buysellquery(false, item)` to the shop owner (contract revision 5, row `cb-043`), veto: `false` refuses the
    /// sale; a class without the method allows it.
    pub fn buysellquery(owner: InstanceId, item: Guid) -> Event {
        Event::new(
            Callback::BuySellQuery,
            Target::Instance(owner),
            vec![Arg::Bool(false), Arg::Int(item)],
        )
    }
    /// `pathended(viewer)` to the camera path owner.
    pub fn pathended(owner: InstanceId, viewer: Guid) -> Event {
        Event::new(
            Callback::PathEnded,
            Target::Instance(owner),
            ints(&[viewer]),
        )
    }
    /// `videoended(id)` to the video owner.
    pub fn videoended(owner: InstanceId, id: i32) -> Event {
        Event::new(Callback::VideoEnded, Target::Instance(owner), ints(&[id]))
    }
    /// `textended(reader)` to the text owner, then the reader's capturers except the owner.
    pub fn textended(owner: InstanceId, reader: Guid) -> Event {
        Event::new(
            Callback::TextEnded,
            Target::Text { owner, reader },
            ints(&[reader]),
        )
    }
}
