//! Disciplines, effects, blood pool, frenzy and feeding.
//!
//! * [`data`]: the `game.ndg` / `game.ndd` catalogue and the `effects.ned` table as this system reads them;
//! * [`rules`]: the pure rules: costs, requirements, the fizzle and resist decisions of the shipped scripts, the
//!   target table, frenzy thresholds and feeding numbers;
//! * [`world`]: [`DisciplineWorld`], what the system needs from the engine (implemented by the engine integration,
//!   m6-int-scn, and by fakes in the tests);
//! * [`effects`], [`frenzy`], [`casting`], [`feeding`]: the parts of [`Disciplines`], the system itself;
//! * [`service`]: [`DisciplineService`], the `ActorEffects` / `ActorDisciplines` services of the `CodexActor` natives
//!   and the `DisciplineStates` service of the `CodexPlayer` natives.
//!
//! The discipline and effect scripts are the shipped Java classes, run unchanged by the script host: this system
//! calls `cancast` in the request, `cast` at the cast point and the effect events, and the scripts make their own
//! `Math.random()` draws. The engine draws of §7.2 and §8 come from the world's one engine generator.
//!
//! Per tick the engine calls [`Disciplines::update_actor`] for each actor in update order (effects, cast points,
//! feeding), and [`Disciplines::actor_died`] from combat's death sequence.

pub mod casting;
pub mod data;
pub mod effects;
pub mod feeding;
pub mod frenzy;
pub mod rules;
pub mod service;
pub mod world;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

pub use casting::{CastOptions, Refusal, Started};
pub use data::{Catalogue, EffectTable};
pub use service::DisciplineService;
pub use world::{DisciplineWorld, Id};

/// The disciplines system of one game.
#[derive(Debug, Default)]
pub struct Disciplines {
    pub catalogue: Catalogue,
    pub effect_table: EffectTable,
    fx: RefCell<effects::EffectState>,
    discs: RefCell<BTreeMap<Id, casting::ActorDisciplines>>,
    feeding: RefCell<feeding::FeedingState>,
    frenzied: RefCell<BTreeSet<Id>>,
    /// A network game's client: effects start and end only by the host's messages.
    remote: std::cell::Cell<bool>,
    /// A start or end from the host's message is being carried out.
    from_host: std::cell::Cell<bool>,
}

impl Disciplines {
    pub fn new(catalogue: Catalogue, effect_table: EffectTable) -> Disciplines {
        Disciplines {
            catalogue,
            effect_table,
            ..Disciplines::default()
        }
    }

    /// A network game's client: no effect starts or
    /// ends but by the host's messages ([`Disciplines::add_effect_from_host`], [`Disciplines::end_effect_from_host`]);
    /// expiry, one-shot ends and over-time actions are the host's. Off in single player.
    pub fn set_remote(&self, on: bool) {
        self.remote.set(on);
    }

    /// Whether effects are the host's ([`Disciplines::set_remote`]).
    pub fn is_remote(&self) -> bool {
        self.remote.get()
    }

    /// A local start or end is refused on a network game's client.
    fn remote_refused(&self) -> bool {
        self.remote.get() && !self.from_host.get()
    }

    /// From the start-up tables of an install.
    pub fn from_tables(t: &vtm_formats::ent::Tables) -> Disciplines {
        Disciplines::new(
            Catalogue::from_tables(&t.groups, &t.disciplines),
            EffectTable::from_table(&t.effects),
        )
    }

    /// One update of an actor: its effects, its cast point when due, its feeding.
    pub fn update_actor<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        self.update_effects(w, a);
        self.update_casts(w, a);
        self.update_feeding(w, a);
    }

    /// The actor's effect step inside its own update (§5.2 rev 17, Q584: after its brain's think, before its action
    /// and animation steps): a one-shot effect started on it later in the frame is ended by its next update.
    pub fn effect_step<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        self.update_effects(w, a);
        self.thing_updated(a);
    }

    /// The rest of an actor's update after the frame's thing updates: its effect step when its own update made none
    /// ([`Disciplines::effect_step`]), its cast point when due, its feeding.
    pub fn update_actor_after_pass<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        if !self.fx.borrow().updated.contains(&a) {
            self.update_effects(w, a);
        }
        self.update_casts(w, a);
        self.update_feeding(w, a);
    }

    /// The parts of a death that belong to this system: a started cast is dropped,
    /// frenzy is over, a feed it was making ends (its restraint on the victim ends), every effect but the persistent
    /// ones ends, and so do the effects with flag 0x10 it created. A feed on it goes on: the next drain kills.
    pub fn actor_died<W: DisciplineWorld + ?Sized>(&self, w: &W, a: Id) {
        self.cancel_cast(a);
        self.frenzied.borrow_mut().remove(&a);
        // §8.4 rev 12: a feeder's death ends its feed as `StopFeeding` does and releases the victim.
        self.feeder_died(w, a);
        self.end_all_effects(w, a, true);
        self.creator_died(w, a);
    }

    /// Forgets a removed thing.
    pub fn forget(&self, a: Id) {
        self.forget_effects(a);
        self.discs.borrow_mut().remove(&a);
        self.frenzied.borrow_mut().remove(&a);
        let mut f = self.feeding.borrow_mut();
        f.feeds.remove(&a);
        f.approaching.remove(&a);
        f.motion_until.remove(&a);
    }
}
