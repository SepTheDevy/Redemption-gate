//! `vtm-dplay`: the DirectPlay 4 wire protocol, implemented from Microsoft's Open Specifications [MC-DPL4CS]
//! revision 20.0 ("DirectPlay 4 Protocol: Core and Service Providers") and [MC-DPL4R] revision 15.0 ("DirectPlay 4
//! Protocol: Reliable"). It depends on no game crate and no external crate.
//!
//! - [`wire`], [`structs`], [`msg`]: the structures and every message of [MC-DPL4CS] section 2.
//! - [`sp`]: the TCP/IP service-provider framing (2.1, 2.2.6) and the stream deframer.
//! - [`reliable`]: the frames and the link state machine of [MC-DPL4R].
//! - [`packetize`]: the large-message fragments of [MC-DPL4CS] 3.1.4.18.
//! - [`engine`]: a sans-IO endpoint (session host and joiner, [MC-DPL4CS] section 3).
//! - [`profile`]: the game's profile of `dplay profile` as a configuration of the above.
//! - [`memnet`]: an in-memory network with loss, reordering and duplication; [`io`]: a driver over std UDP and TCP
//!   sockets bound to caller-given addresses.
//!
//! `README` lists the sections implemented and every choice made where the documents are silent.

pub mod engine;
pub mod io;
pub mod memnet;
pub mod msg;
pub mod packetize;
pub mod profile;
pub mod reliable;
pub mod rng;
pub mod sp;
pub mod structs;
pub mod wire;

pub use engine::{
    Config, Endpoint, Event, LocalPorts, NameTableForm, Route, ServerPlayer, SessionInfo,
    SessionParams, Target, Transmit,
};
pub use wire::Guid;
