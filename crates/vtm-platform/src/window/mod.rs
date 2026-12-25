//! The game window: creation at a requested resolution (windowed or fullscreen), the event pump that feeds
//! [`crate::input::Input`], focus / active state, the close request, and native handles for the render device.
//!
//! The SDL3 implementation ([`Window`]) needs the `sdl` feature. The types here (configuration, events, activity
//! rules) are backend-independent.

#[cfg(feature = "sdl")]
mod sdl;
pub mod trace;

#[cfg(feature = "sdl")]
pub use sdl::{PointerPicture, Window, WindowError};

/// Windowed or fullscreen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DisplayMode {
    #[default]
    Windowed,
    /// Fullscreen on the window's display (the desktop resolution; the renderer scales the game image).
    Fullscreen,
    /// Fullscreen with a native mode selected from the monitor's mode list.
    Exclusive,
}

/// How to open the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowConfig {
    pub title: String,
    /// Window size in window coordinates (also the initial game resolution), e.g. 640 × 480 or 1024 × 768.
    pub width: u32,
    pub height: u32,
    pub mode: DisplayMode,
    /// Behave as if the window always had the input focus (test mode `keep_active`, scenario format §3).
    pub keep_active: bool,
    /// Never shown (checks of the presentation without a picture on the desktop).
    pub hidden: bool,
}

impl WindowConfig {
    /// A windowed, focus-following window of this size.
    pub fn new(title: impl Into<String>, width: u32, height: u32) -> Self {
        WindowConfig {
            title: title.into(),
            width,
            height,
            mode: DisplayMode::Windowed,
            keep_active: false,
            hidden: false,
        }
    }
}

/// What the event pump reports about the window itself (input goes to [`crate::input::Input`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowEvent {
    /// The game became active (`true`) or inactive (`false`): the input focus came or went, unless `keep_active`.
    Activated(bool),
    /// The user (or the system) asked to close the window. The engine decides when to close.
    CloseRequested,
    /// New window size in window coordinates.
    Resized {
        width: u32,
        height: u32,
    },
    Shown,
    Hidden,
    Minimized,
    Restored,
    MouseEntered,
    MouseLeft,
}

impl WindowEvent {
    /// Neutral text of the event (trace records, tools).
    pub fn describe(&self) -> String {
        match self {
            WindowEvent::Activated(a) => format!("activated active={}", u8::from(*a)),
            WindowEvent::CloseRequested => "close_requested".into(),
            WindowEvent::Resized { width, height } => format!("resized w={width} h={height}"),
            WindowEvent::Shown => "shown".into(),
            WindowEvent::Hidden => "hidden".into(),
            WindowEvent::Minimized => "minimized".into(),
            WindowEvent::Restored => "restored".into(),
            WindowEvent::MouseEntered => "mouse_entered".into(),
            WindowEvent::MouseLeft => "mouse_left".into(),
        }
    }
}

/// The active state: the window has the input focus, or test mode keeps it active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Activity {
    keep_active: bool,
    focused: bool,
}

impl Activity {
    pub fn new(keep_active: bool) -> Self {
        Activity {
            keep_active,
            focused: false,
        }
    }

    pub fn is_active(&self) -> bool {
        self.keep_active || self.focused
    }

    pub fn has_focus(&self) -> bool {
        self.focused
    }

    /// Record a focus change; returns the new active state if it changed.
    pub fn set_focus(&mut self, focused: bool) -> Option<bool> {
        let before = self.is_active();
        self.focused = focused;
        let after = self.is_active();
        (before != after).then_some(after)
    }

    /// Whether a focus loss should release the input devices (never while `keep_active`).
    pub fn releases_input_on_focus_loss(&self) -> bool {
        !self.keep_active
    }
}
