//! SDL3 window backend.

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use sdl3::event::{Event, WindowEvent as SdlWindowEvent};
use sdl3::keyboard::Mod;
use sdl3::mouse::{MouseButton as SdlButton, MouseWheelDirection};

use super::trace::{Subsystem, Trace};
use super::{Activity, DisplayMode, WindowConfig, WindowEvent};
use crate::clip::SdlClipboard;
use crate::input::{DeviceInput, Input, MouseButton, Viewport};

#[derive(Debug, thiserror::Error)]
pub enum WindowError {
    #[error("SDL initialisation failed: {0}")]
    Init(String),
    #[error("window creation failed: {0}")]
    Create(String),
    #[error("display mode change failed: {0}")]
    Mode(String),
}

/// The game window (SDL3). Lives on the thread that created it.
pub struct Window {
    window: sdl3::video::Window,
    pump: sdl3::EventPump,
    video: sdl3::VideoSubsystem,
    sdl: sdl3::Sdl,
    activity: Activity,
    close_requested: bool,
    mode: DisplayMode,
    relative_mouse: bool,
    trace: Trace,
}

impl Window {
    /// Initialise SDL's video subsystem and open the window (centred, shown, with text input on).
    pub fn open(config: &WindowConfig) -> Result<Window, WindowError> {
        // The engine owns the process: SDL installs no signal handlers.
        sdl3::hint::set("SDL_NO_SIGNAL_HANDLERS", "1");
        let sdl = sdl3::init().map_err(|e| WindowError::Init(e.to_string()))?;
        let video = sdl.video().map_err(|e| WindowError::Init(e.to_string()))?;
        let mut builder = video.window(&config.title, config.width, config.height);
        builder.position_centered();
        if config.mode == DisplayMode::Fullscreen {
            builder.fullscreen();
        }
        let window = builder
            .build()
            .map_err(|e| WindowError::Create(e.to_string()))?;
        let pump = sdl
            .event_pump()
            .map_err(|e| WindowError::Init(e.to_string()))?;
        video.text_input().start(&window);
        log::info!(
            "window: SDL {} ({}), {}x{} {:?}",
            sdl3::version::version(),
            video.current_video_driver(),
            config.width,
            config.height,
            config.mode
        );
        Ok(Window {
            window,
            pump,
            video,
            sdl,
            activity: Activity::new(config.keep_active),
            close_requested: false,
            mode: config.mode,
            relative_mouse: false,
            trace: Trace::off(),
        })
    }

    pub fn set_trace(&mut self, trace: Trace) {
        self.trace = trace;
    }

    /// Process every pending system event: input goes to `input` (time-stamped `time_ms`), window events are returned.
    /// A resize resets the input viewport to the whole window. First the pointer is held or released as `input`
    /// wants ([`Input::wants_capture`], relative mouse mode).
    pub fn pump(&mut self, input: &mut Input, time_ms: u32) -> Vec<WindowEvent> {
        let capture = input.wants_capture();
        if self.relative_mouse && !capture {
            // Hand the system pointer back where the game cursor is.
            self.set_relative_mouse(false);
            let (x, y) = input.cursor_in_window();
            self.sdl.mouse().warp_mouse_in_window(&self.window, x, y);
        }
        self.set_relative_mouse(capture);
        input.set_captured(capture);
        let id = self.window.id();
        let mut out = Vec::new();
        let events: Vec<Event> = self.pump.poll_iter().collect();
        for event in events {
            match event {
                Event::Quit { .. } => self.push_close(&mut out),
                Event::Window {
                    window_id,
                    win_event,
                    ..
                } if window_id == id => {
                    self.window_event(win_event, input, time_ms, &mut out);
                }
                Event::KeyDown {
                    scancode: Some(sc),
                    keymod,
                    repeat,
                    ..
                } => {
                    input.device(
                        DeviceInput::Key {
                            scancode: sc as u32,
                            down: true,
                            repeat,
                            ctrl: ctrl(keymod),
                        },
                        time_ms,
                    );
                }
                Event::KeyUp {
                    scancode: Some(sc),
                    keymod,
                    repeat,
                    ..
                } => {
                    input.device(
                        DeviceInput::Key {
                            scancode: sc as u32,
                            down: false,
                            repeat,
                            ctrl: ctrl(keymod),
                        },
                        time_ms,
                    );
                }
                Event::TextInput { text, .. } => input.device(DeviceInput::Text(text), time_ms),
                Event::MouseMotion {
                    x, y, xrel, yrel, ..
                } => {
                    input.device(DeviceInput::MouseMotion { x, y, xrel, yrel }, time_ms);
                }
                Event::MouseButtonDown { mouse_btn, .. } => {
                    if let Some(button) = button(mouse_btn) {
                        input.device(DeviceInput::MouseButton { button, down: true }, time_ms);
                    }
                }
                Event::MouseButtonUp { mouse_btn, .. } => {
                    if let Some(button) = button(mouse_btn) {
                        input.device(
                            DeviceInput::MouseButton {
                                button,
                                down: false,
                            },
                            time_ms,
                        );
                    }
                }
                Event::MouseWheel { y, direction, .. } => {
                    let notches = if direction == MouseWheelDirection::Flipped {
                        -y
                    } else {
                        y
                    };
                    input.device(DeviceInput::Wheel { notches }, time_ms);
                }
                _ => {}
            }
        }
        out
    }

    fn deliver(&self, out: &mut Vec<WindowEvent>, e: WindowEvent) {
        self.trace.emit(Subsystem::Window, "event", || e.describe());
        out.push(e);
    }

    fn push_close(&mut self, out: &mut Vec<WindowEvent>) {
        self.close_requested = true;
        self.deliver(out, WindowEvent::CloseRequested);
    }

    fn window_event(
        &mut self,
        e: SdlWindowEvent,
        input: &mut Input,
        time_ms: u32,
        out: &mut Vec<WindowEvent>,
    ) {
        match e {
            SdlWindowEvent::FocusGained | SdlWindowEvent::FocusLost => {
                let gained = e == SdlWindowEvent::FocusGained;
                if !gained && self.activity.releases_input_on_focus_loss() {
                    input.device(DeviceInput::FocusLost, time_ms);
                }
                if let Some(active) = self.activity.set_focus(gained) {
                    self.deliver(out, WindowEvent::Activated(active));
                }
            }
            SdlWindowEvent::CloseRequested => self.push_close(out),
            SdlWindowEvent::Resized(w, h) => {
                let (width, height) =
                    (u32::try_from(w).unwrap_or(0), u32::try_from(h).unwrap_or(0));
                input.set_viewport(Viewport::full(width, height));
                self.deliver(out, WindowEvent::Resized { width, height });
            }
            SdlWindowEvent::Shown => self.deliver(out, WindowEvent::Shown),
            SdlWindowEvent::Hidden => self.deliver(out, WindowEvent::Hidden),
            SdlWindowEvent::Minimized => self.deliver(out, WindowEvent::Minimized),
            SdlWindowEvent::Restored => self.deliver(out, WindowEvent::Restored),
            SdlWindowEvent::MouseEnter => self.deliver(out, WindowEvent::MouseEntered),
            SdlWindowEvent::MouseLeave => self.deliver(out, WindowEvent::MouseLeft),
            _ => {}
        }
    }

    /// The game is active (has the focus, or test mode keeps it active).
    pub fn is_active(&self) -> bool {
        self.activity.is_active()
    }

    /// The window has the real input focus.
    pub fn has_focus(&self) -> bool {
        self.activity.has_focus()
    }

    /// A close was requested (window close button, system quit, or [`Window::request_close`]).
    pub fn close_requested(&self) -> bool {
        self.close_requested
    }

    /// Ask for the normal close path (a scenario's quit uses it).
    pub fn request_close(&mut self) {
        self.close_requested = true;
        self.trace
            .emit(Subsystem::Window, "request_close", || "-".into());
    }

    /// Window size in window coordinates (the units of mouse positions).
    pub fn size(&self) -> (u32, u32) {
        self.window.size()
    }

    /// Drawable size in pixels (differs from [`Window::size`] on high-density displays).
    pub fn pixel_size(&self) -> (u32, u32) {
        self.window.size_in_pixels()
    }

    /// The full-screen modes (width, height) of the window's display in the order the device reports them, each size
    /// once (SDL lists a size once per refresh rate and pixel density); empty when the display reports none.
    pub fn fullscreen_modes(&self) -> Vec<(u32, u32)> {
        let Ok(modes) = self
            .window
            .get_display()
            .and_then(|d| d.get_fullscreen_modes())
        else {
            return Vec::new();
        };
        let mut out: Vec<(u32, u32)> = Vec::new();
        for m in modes {
            let size = (m.w.max(0) as u32, m.h.max(0) as u32);
            if !out.contains(&size) {
                out.push(size);
            }
        }
        out
    }

    pub fn display_mode(&self) -> DisplayMode {
        self.mode
    }

    /// Change the size and the windowed / fullscreen mode.
    pub fn set_resolution(
        &mut self,
        width: u32,
        height: u32,
        mode: DisplayMode,
    ) -> Result<(), WindowError> {
        if mode == DisplayMode::Windowed && self.mode == DisplayMode::Fullscreen {
            self.window
                .set_fullscreen(false)
                .map_err(|e| WindowError::Mode(e.to_string()))?;
        }
        self.window
            .set_size(width, height)
            .map_err(|e| WindowError::Mode(e.to_string()))?;
        if mode == DisplayMode::Fullscreen {
            self.window
                .set_fullscreen(true)
                .map_err(|e| WindowError::Mode(e.to_string()))?;
        }
        // On asynchronous window systems the change is only requested above: wait (a bounded time) until it is in
        // force, so the next frame sees the new size.
        if !self.window.sync() {
            log::debug!("window: the size change is still pending");
        }
        self.mode = mode;
        self.trace.emit(Subsystem::Window, "set_resolution", || {
            format!("w={width} h={height} mode={mode:?}")
        });
        Ok(())
    }

    /// Relative mouse mode (pointer hidden and confined, motion still reported).
    pub fn set_relative_mouse(&mut self, on: bool) {
        if on != self.relative_mouse {
            self.relative_mouse = on;
            self.sdl.mouse().set_relative_mouse_mode(&self.window, on);
        }
    }

    /// Show or hide the system pointer over the window (the game draws its own cursor).
    pub fn show_cursor(&self, show: bool) {
        self.sdl.mouse().show_cursor(show);
    }

    /// The system clipboard.
    pub fn clipboard(&self) -> SdlClipboard {
        SdlClipboard::new(self.video.clipboard(), self.trace.clone())
    }

    /// The name of SDL's video driver (`x11`, `wayland`, `windows`, `cocoa`, ...).
    pub fn video_driver(&self) -> String {
        self.video.current_video_driver().to_owned()
    }

    /// The underlying SDL window.
    pub fn sdl_window(&self) -> &sdl3::video::Window {
        &self.window
    }
}

impl HasWindowHandle for Window {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}

impl HasDisplayHandle for Window {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.window.display_handle()
    }
}

fn ctrl(m: Mod) -> bool {
    m.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
}

fn button(b: SdlButton) -> Option<MouseButton> {
    match b {
        SdlButton::Left => Some(MouseButton::Left),
        SdlButton::Right => Some(MouseButton::Right),
        SdlButton::Middle => Some(MouseButton::Middle),
        SdlButton::X1 => Some(MouseButton::X1),
        SdlButton::X2 => Some(MouseButton::X2),
        SdlButton::Unknown => None,
    }
}

/// What the player's keyboard layout prints on a key (`A` for the DirectInput key `Q` on an AZERTY keyboard).
pub fn key_label(dik: crate::input::Dik) -> Option<String> {
    use sdl3::keyboard::{Keycode, Scancode};
    let code = Scancode::from_i32(i32::try_from(dik.to_scancode()?).ok()?)?;
    let name = Keycode::from_scancode(code, sdl3::sys::keycode::SDL_KMOD_NONE, false)?.name();
    (!name.is_empty()).then_some(name)
}
