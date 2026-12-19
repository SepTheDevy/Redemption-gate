//! Party membership, experience, ranks, the advancement screen and the character pane (spec `party`,
//! APPROVED revision 5).
//!
//! * [`rank`]: actor types, the rank of a total, rank titles and bonuses;
//! * [`cost`]: stat and discipline costs of the advancement screen;
//! * [`data`]: [`PartyData`], the discipline, group and clan tables the costs read;
//! * [`host`]: [`PartyHost`], what the party needs from the engine (m6-int-scn implements it; tests use fakes);
//! * [`system`]: [`PartySystem`]: slots, current player, the follow flag, stances, experience, awards and rank-ups;
//! * [`advance`]: the advancement screen on [`PartySystem`] and [`AdvanceSetup`], the `SetupAdvance` /
//!   `Advance` request of the location sequence;
//! * [`pane`]: the character pane's values;
//! * [`discpane`]: the discipline pane's tabs and slots;
//! * [`file`]: the stats a character file gives a player;
//! * [`services`]: the natives' `Party` service on [`PartySystem`].

pub mod advance;
pub mod cost;
pub mod data;
pub mod discpane;
pub mod file;
pub mod host;
pub mod pane;
pub mod rank;
pub mod services;
pub mod system;

pub use advance::{AdvanceRequest, AdvanceSetup, Control, HoverText, Outcome, StartState};
pub use data::{ClanInfo, DisciplineInfo, PartyData};
pub use host::{DisciplineLevel, EndScreen, PartyHost};
pub use pane::{DamageField, PaneInputs, PaneValue, WeaponState};
pub use rank::ActorType;
pub use system::{Experience, FOLLOW_FLAG, PartySystem};
