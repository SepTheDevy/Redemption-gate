//! The system clipboard through SDL3 (needs SDL's video subsystem, which the window backend initialises).

use super::{ClipError, Clipboard, trace_get, trace_set};
use crate::trace::Trace;

/// The desktop clipboard. Obtained from the window ([`crate::window::Window::clipboard`]).
pub struct SdlClipboard {
    util: sdl3::clipboard::ClipboardUtil,
    trace: Trace,
}

impl SdlClipboard {
    pub(crate) fn new(util: sdl3::clipboard::ClipboardUtil, trace: Trace) -> Self {
        SdlClipboard { util, trace }
    }

    pub fn set_trace(&mut self, trace: Trace) {
        self.trace = trace;
    }
}

impl Clipboard for SdlClipboard {
    fn text(&mut self) -> Option<String> {
        let t = if self.util.has_clipboard_text() {
            self.util.clipboard_text().ok()
        } else {
            None
        };
        trace_get(&self.trace, t.as_deref());
        t
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipError> {
        trace_set(&self.trace, text);
        self.util
            .set_clipboard_text(text)
            .map_err(|e| ClipError::Backend(e.to_string()))
    }

    fn has_text(&mut self) -> bool {
        self.util.has_clipboard_text()
    }
}
