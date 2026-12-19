//! The party system behind the natives' service trait [`misc::Party`] (`CodexPlayer` §3.1, §3.2 of
//! `natives misc`). The `SetupAdvance` / `Advance` part of the location sequence is [`super::AdvanceSetup`].

use vtm_script::bridge::Guid;

use super::host::PartyHost;
use super::system::PartySystem;
use crate::services::misc;

impl<H: PartyHost> misc::Party for PartySystem<H> {
    fn current_player(&self) -> Guid {
        self.current()
    }

    fn party(&self) -> Vec<Guid> {
        self.members()
    }

    fn in_party(&self, p: Guid) -> bool {
        self.is_member(p)
    }

    fn is_dead(&self, a: Guid) -> bool {
        self.host.is_dead(a)
    }

    fn set_current_player(&self, p: Guid) {
        self.set_current(p);
    }

    fn add_to_party(&self, p: Guid) {
        self.join(p);
    }

    fn remove_from_party(&self, p: Guid) {
        self.leave(p);
    }

    fn award_experience(&self, p: Guid, xp: i32) {
        self.award(p, xp);
    }
}
