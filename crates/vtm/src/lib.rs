//! The engine: start-up, the frame loop with its clocks, the scenario driver and the run directory.
//!
//! - [`clock`]: the frame clock: readings, game time, time scale, pause, location-start re-base.
//! - [`engine`]: frames, modes, the main-menu opening, requests, location starts, the shutdown.
//! - [`hooks`]: the hook points for the engine subsystems; [`stubs`]: their placeholders.
//! - [`driver`]: tick points, checkpoints and scenario steps.
//! - [`videos`]: the start-up video sequence on the [`hooks::StartupVideos`] hook.
//! - [`menus`]: the menu runtime on the [`hooks::Menus`] hook; [`sound`]: the sound system on the
//!   [`hooks::Audio`] hook; [`present`]: the 2D pass on the [`hooks::Presenter`] hook; [`data`]: game data access.
//! - [`game`]: the game modules (location load, movement, animation, camera) on the [`hooks::Game`] hook.
//! - [`scene3d`]: the scene pass of frames that show the world (game side and device side); [`particles`]: the
//!   particle emitters of a location; [`hd`]: the optional HD texture replacement of `vtm play`;
//!   [`uihd`]: its interface art.
//! - [`display`]: the game resolution the subsystems share and its changes by the display options.
//! - [`netplay`]: the link between a joined client's session and the running game.
//! - [`run`]: the `vtm run` command; [`play`]: the `vtm play` command; [`bench`]: the `vtm bench` command; [`paths`]: where the bundled libraries, the
//!   script runtime and the per-user settings are found.

pub mod bench;
pub mod camclip;
pub mod charview;
pub mod clock;
pub mod data;
pub mod display;
pub mod driver;
pub mod engine;
pub mod game;
pub mod hd;
pub mod hooks;
pub mod live;
pub mod menus;
pub mod mp;
pub mod mpadv;
pub mod mpnet;
pub mod nethost;
pub mod netplay;
pub mod particles;
pub mod paths;
pub mod perfhud;
pub mod play;
pub mod present;
pub mod ptrace;
pub mod run;
pub mod scene3d;
pub mod script;
pub mod sound;
pub mod startloads;
pub mod stubs;
pub mod uihd;
pub mod videos;
pub mod wtrace;
