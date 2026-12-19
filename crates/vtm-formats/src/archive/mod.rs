//! Archives (`.nob`) and resource lookup.
//!
//! * [`zip`]: the archive file as the game reads it: end record in the last 22 bytes, central directory, member
//!   keys, member data.
//! * [`member`]: the read view of an open member, end-flag, last-byte and CR rules included.
//! * [`lookup`]: the archives of every data root and the lookup precedence, resolved paths, creates,
//!   the start-up listings.
//! * [`request`]: what the game asks for, with the default-extension rules of [`ext`].
//!
//! `classes.zip` is never part of the archive set: only `*.nob` names are mounted.

pub mod ext;
pub mod lookup;
pub mod member;
pub mod request;
pub mod zip;

pub use lookup::{Found, Lookup, Mounted, Opened, ResStream, Resources};
pub use member::MemberStream;
pub use request::{Request, Resource, RulesFile};
pub use zip::{Archive, Entry};
