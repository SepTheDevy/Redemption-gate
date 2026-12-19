//! Clipboard text.
//!
//! The system clipboard holds UTF-8 text (SDL). The game reads clipboard text as 8-bit Windows text: Windows-1252
//! bytes with CR LF line ends ([`Clipboard::game_text`]). [`MemoryClipboard`] is a process-local clipboard for tests
//! and test-mode runs, which must not depend on what the desktop's clipboard holds.

pub use crate::cp1252;
#[cfg(feature = "sdl")]
mod sdl;

#[cfg(feature = "sdl")]
pub use sdl::SdlClipboard;

use crate::trace::{Subsystem, Trace};

#[derive(Debug, thiserror::Error)]
pub enum ClipError {
    #[error("clipboard: {0}")]
    Backend(String),
}

/// A text clipboard.
pub trait Clipboard {
    /// The clipboard text, `None` if the clipboard holds no text.
    fn text(&mut self) -> Option<String>;

    /// Replace the clipboard content with this text.
    fn set_text(&mut self, text: &str) -> Result<(), ClipError>;

    /// Whether the clipboard holds text.
    fn has_text(&mut self) -> bool {
        self.text().is_some_and(|t| !t.is_empty())
    }

    /// The text as the game reads it: Windows-1252 (`?` for characters it lacks), CR LF line ends.
    fn game_text(&mut self) -> Option<Vec<u8>> {
        self.text().map(|t| cp1252::to_crlf(&cp1252::encode(&t)))
    }

    /// Set the clipboard from game text (Windows-1252 bytes).
    fn set_game_text(&mut self, bytes: &[u8]) -> Result<(), ClipError> {
        self.set_text(&cp1252::decode(bytes))
    }
}

/// A clipboard that lives in this process only.
#[derive(Debug, Default)]
pub struct MemoryClipboard {
    text: Option<String>,
    trace: Trace,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_trace(&mut self, trace: Trace) {
        self.trace = trace;
    }
}

impl Clipboard for MemoryClipboard {
    fn text(&mut self) -> Option<String> {
        let t = self.text.clone();
        trace_get(&self.trace, t.as_deref());
        t
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipError> {
        trace_set(&self.trace, text);
        self.text = Some(text.to_owned());
        Ok(())
    }
}

fn trace_get(trace: &Trace, text: Option<&str>) {
    trace.emit(Subsystem::Clip, "get", || match text {
        Some(t) => format!("-> len={}", t.len()),
        None => "-> none".into(),
    });
}

fn trace_set(trace: &Trace, text: &str) {
    trace.emit(Subsystem::Clip, "set", || format!("len={}", text.len()));
}
