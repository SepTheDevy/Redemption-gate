//! Platform layer: window, input, time and clipboard (through SDL3), filesystem access and configuration
//! ([`cfg`]: masquerade.ini and the emulated registry), the Windows-1252 code page table ([`cp1252`]) and the release
//! version of the build ([`release`]).
//!
//! Feature `sdl` (default) adds the SDL3 window backend ([`window::Window`]) and the system clipboard
//! ([`clip::SdlClipboard`]); everything else works without it.

pub mod cfg;
pub mod clip;
pub mod cp1252;
pub mod draws;
pub mod fs;
pub mod input;
pub mod release;
pub mod time;
pub mod window;

pub use window::trace;
