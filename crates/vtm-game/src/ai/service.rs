//! The `ActorAi` service of the `CodexActor` natives (`services::actor`; `natives actor` §8) on top of [`Ai`], and
//! the master-flag word of `Codex.AIGetMainFlags`.

use std::cell::Cell;
use std::rc::Rc;

use vtm_script::bridge::Guid;
use vtm_script::natives::actor::AiState;

use super::system::Ai;
use super::world::AiWorld;
use crate::services::actor::ActorAi;
use crate::services::codex::AiMainFlags;

/// The AI service of one world.
pub struct AiService<W: ?Sized> {
    pub ai: Rc<Ai>,
    pub world: Rc<W>,
}

impl<W: AiWorld + ?Sized> AiService<W> {
    pub fn new(ai: Rc<Ai>, world: Rc<W>) -> AiService<W> {
        AiService { ai, world }
    }
}

impl<W: AiWorld + ?Sized> ActorAi for AiService<W> {
    fn ai(&self, a: Guid) -> Option<AiState> {
        self.ai.state(&*self.world, a)
    }

    /// `AISetTarget`: target, timers, pets, wake-up, then mode `AI_MODE_ENEMY` even when refused or locked.
    fn ai_set_target(&self, a: Guid, target: Guid) {
        self.ai.native_set_target(&*self.world, a, target);
    }

    fn ai_set_locked(&self, a: Guid, locked: bool) {
        self.ai.set_locked(a, locked);
    }
}

/// The process-wide master flag word: 0 at start and after a game is left or loaded.
#[derive(Debug, Default)]
pub struct MainFlagWord(pub Cell<i32>);

impl MainFlagWord {
    /// The reset when a game is left or loaded: the whole word becomes 0.
    pub fn reset(&self) {
        self.0.set(0);
    }
}

impl AiMainFlags for MainFlagWord {
    fn main_flags(&self) -> i32 {
        self.0.get()
    }

    fn set_main_flags(&self, word: i32) {
        self.0.set(word);
    }
}
