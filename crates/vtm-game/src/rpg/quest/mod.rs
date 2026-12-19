//! Quests, journal and chronicle progression.
//!
//! * [`log`]: the quest log of 64 slots, the quest state machine of §2 (states absent / open / complete, rules A and
//!   B, items and steps), the experience awards of §4 and the saved log of §7;
//! * [`journal`]: the eight journal rows and their icons, the hover popup and the quest-button
//!   flash;
//! * [`system`]: [`QuestSystem`], the log with its announcements, awards and journal behind the `CodexQuest` natives,
//!   talking to the engine through [`QuestHost`];
//! * [`location`]: [`Locations`], residency, location requests, scene changes, the chronicle start and change and the
//!   saved locations, talking to the engine through [`LocationEngine`].
//!
//! The engine integration (world loading, script callbacks, the scenario runs) implements the two traits (m5-int).

pub mod journal;
pub mod location;
pub mod log;
pub mod system;

pub use journal::{
    ButtonLook, FLASH_END_MS, JournalRow, Popup, QuestButtonFlash, RowSource, UI_QUESTCHANGED,
};
pub use location::{LocationEngine, Locations, Request, Restored, SavedLocations, SceneLoad};
pub use log::{Change, ItemError, Quest, QuestLog, QuestState, SavedQuestLog};
pub use system::{QuestHost, QuestSystem};
