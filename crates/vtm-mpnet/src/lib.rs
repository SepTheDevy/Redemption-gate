//! `vtm-mpnet`: the protocol side of the game's LAN multiplayer, on top of `vtm-dplay`: the lobby, forming a game and,
//! as a client, playing in a started game.
//!
//! - [`lobby`]: the LAN lobby's broadcast datagrams, periods, lists and expiry.
//! - [`packet`]: message runs in a DirectPlay payload, batching, flush, guarantee, the cut.
//! - [`msg`]: the message bodies of a forming game (`session` part 1, `messages rpg`,
//!   `messages seq` §4.3).
//! - [`session`]: the host and the client of a forming game and the client of a started
//!   game (part 2, §15–§32; the host's side of play is the game's, through [`session::SessionEvent::FromSlot`]).
//! - [`mirror`]: a model of a client's world in play (the things the host describes).
//! - [`dp`]: the drivers that carry a session's DirectPlay endpoint (std sockets, or an in-memory LAN).
//! - [`play_msg`]: the message bodies of play (`session` part 2, `messages thing`, `messages seq`,
//!   `messages rpg`).
//! - [`text`]: the 32-byte text fields.
//!
//! The crate depends on no game crate: the game supplies its characters through [`session::HostWorld`],
//! [`msg::JoinRequest`] and [`session::ClientCharacter`], and a client's world in play through
//! [`session::ClientWorld`]. `README` lists the choices made where the specs are silent.

pub mod dp;
pub mod lobby;
pub mod mirror;
pub mod msg;
pub mod packet;
pub mod play_msg;
pub mod session;
pub mod text;

/// A model of a host's world in play for the tests of the host's side of a started game (`session::HostPlayWorld`).
pub mod host_model;
