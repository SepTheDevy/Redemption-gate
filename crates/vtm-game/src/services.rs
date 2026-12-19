//! Game services behind the script natives: one module per native group, each declaring the service traits its
//! natives call (`docs` of each module; the natives live in `vtm_script::natives`).

pub mod actor;
pub mod codex;
pub mod misc;
pub mod seq;
pub mod thing;
