//! The multiplayer data layer of the screens of `mp screens` §4 and `mp files`: the
//! character ([`character`]), the `Crypt` folder of character files ([`crypt`]) and the lists the create screens show
//! ([`lists`]: models, clans, chronicles). No UI and no network here.

pub mod character;
pub mod crypt;
pub mod lists;

pub use character::{
    CharacterKind, Details, JoinFields, MpCharacter, MpError, ViewModels, view_models,
};
pub use crypt::{Crypt, CryptRow};
pub use lists::{ChronicleRow, ClanRow, ModelRow, chronicle_list, clan_list, model_list};
