//! SDL3 window backend.

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use sdl3::event::{Event, WindowEvent as SdlWindowEvent};
use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::mouse::{Cursor, MouseButton as SdlButton, MouseWheelDirection};
use sdl3::pixels::PixelFormat;
use sdl3::surface::Surface;

use super::trace::{Subsystem, Trace};
use super::{Activity, DisplayMode, WindowConfig, WindowEvent};
use crate::clip::SdlClipboard;
use crate::input::{DeviceInput, Dik, Input, MouseButton, Viewport, dik, printed};

#[derive(Debug, thiserror::Error)]
pub enum WindowError {
    #[error("SDL initialisation failed: {0}")]
    Init(String),
    #[error("window creation failed: {0}")]
    Create(String),
    #[error("display mode change failed: {0}")]
    Mode(String),
    #[error("mouse cursor failed: {0}")]
    Pointer(String),
}

/// A picture for the system mouse cursor: rows of blue, green, red and straight alpha from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerPicture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// The pixel that points.
    pub hot: (i32, i32),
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
    /// The cursor in use: SDL needs it alive for as long as it shows it.
    pointer: Option<Cursor>,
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
        // The presenter maps the drawable back to logical mouse coordinates.
        // Without this flag SDL supplies a half-resolution surface on Retina.
        #[cfg(target_os = "macos")]
        builder.high_pixel_density();
        if config.mode == DisplayMode::Fullscreen {
            builder.fullscreen();
        }
        if config.hidden {
            builder.hidden();
        }
        let window = builder
            .build()
            .map_err(|e| WindowError::Create(e.to_string()))?;
        let pump = sdl
            .event_pump()
            .map_err(|e| WindowError::Init(e.to_string()))?;
        video.text_input().start(&window);
        printed::learn(|key| writes(key.to_scancode()?));
        log::info!(
            "window: SDL {} ({}), {}x{} {:?}",
            sdl3::version::version(),
            video.current_video_driver(),
            config.width,
            config.height,
            config.mode
        );
        let mut result = Window {
            window,
            pump,
            video,
            sdl,
            activity: Activity::new(config.keep_active),
            close_requested: false,
            mode: if config.mode == DisplayMode::Exclusive {
                DisplayMode::Windowed
            } else {
                config.mode
            },
            relative_mouse: false,
            pointer: None,
            trace: Trace::off(),
        };
        if config.mode == DisplayMode::Exclusive {
            result.set_resolution(config.width, config.height, config.mode)?;
        }
        Ok(result)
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
                    // Cocoa also delivers its menu shortcuts to SDL. Command-Q
                    // should request quit without turning the camera first.
                    #[cfg(target_os = "macos")]
                    if keymod.intersects(Mod::LGUIMOD | Mod::RGUIMOD) {
                        continue;
                    }
                    let key = dik::from_scancode(sc as u32);
                    if !repeat && key.is_some_and(|k: Dik| printed::stale(k, writes(sc as u32))) {
                        printed::learn(|key| writes(key.to_scancode()?));
                    }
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

    /// Forget a close request the game turned down.
    pub fn keep_open(&mut self) {
        self.close_requested = false;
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

    /// Read the OS-facing state, including whether SDL has an explicit fullscreen mode.
    pub fn actual_mode(&self) -> DisplayMode {
        if self.window.fullscreen_state() == sdl3::video::FullscreenType::Off {
            DisplayMode::Windowed
        } else if self.window.display_mode().is_some() {
            DisplayMode::Exclusive
        } else {
            DisplayMode::Fullscreen
        }
    }

    /// Enable normal resizing on a window whose renderer tracks the drawable.
    pub fn allow_resize(&mut self, title: &str) -> Result<(), WindowError> {
        self.window
            .set_title(title)
            .map_err(|e| WindowError::Mode(e.to_string()))?;
        // SAFETY: this is a live SDL window owned by the main thread. The Rust
        // wrapper exposes the resizable flag on the builder only.
        if !unsafe { sdl3::sys::video::SDL_SetWindowResizable(self.window.raw(), true) } {
            return Err(WindowError::Mode(sdl3::get_error().to_string()));
        }
        self.window
            .set_minimum_size(640, 360)
            .map_err(|e| WindowError::Mode(e.to_string()))
    }

    /// Keep a normal window (including its border) on the current monitor.
    pub fn fit_window(&self, desired: (u32, u32)) -> (u32, u32) {
        let Ok(bounds) = self
            .window
            .get_display()
            .and_then(|d| d.get_usable_bounds())
        else {
            return desired;
        };
        let w = bounds.width().saturating_sub(24).max(640);
        let h = bounds.height().saturating_sub(56).max(360);
        let cells = (desired.0.min(w) / 16).min(desired.1.min(h) / 9).max(40);
        (16 * cells, 9 * cells)
    }

    pub fn centre_window(&mut self) {
        use sdl3::video::WindowPos::Positioned;
        if let Ok(bounds) = self
            .window
            .get_display()
            .and_then(|d| d.get_usable_bounds())
        {
            let (w, h) = self.size();
            let x = bounds.x() + (bounds.width() as i32 - w as i32) / 2;
            let y = bounds.y() + (bounds.height() as i32 - h as i32) / 2 + 10;
            self.window.set_position(Positioned(x), Positioned(y));
            self.window.sync();
        }
    }

    /// Change the size and the windowed / fullscreen mode.
    pub fn set_resolution(
        &mut self,
        width: u32,
        height: u32,
        mode: DisplayMode,
    ) -> Result<(), WindowError> {
        // Only select a mode the active monitor really advertises, at its
        // desktop dimensions and nearest refresh. Never force a 720p desktop.
        let native = if mode == DisplayMode::Exclusive {
            let display = self
                .window
                .get_display()
                .map_err(|e| WindowError::Mode(e.to_string()))?;
            let desktop = display
                .get_mode()
                .map_err(|e| WindowError::Mode(e.to_string()))?;
            let modes = display
                .get_fullscreen_modes()
                .map_err(|e| WindowError::Mode(e.to_string()))?;
            Some(
                modes
                    .into_iter()
                    .filter(|m| (m.w, m.h) == (desktop.w, desktop.h))
                    .min_by(|a, b| {
                        (a.refresh_rate - desktop.refresh_rate)
                            .abs()
                            .total_cmp(&(b.refresh_rate - desktop.refresh_rate).abs())
                    })
                    .ok_or_else(|| {
                        WindowError::Mode("no exclusive desktop mode on this monitor".into())
                    })?,
            )
        } else {
            None
        };
        if mode == DisplayMode::Windowed && self.actual_mode() != DisplayMode::Windowed {
            self.window
                .set_fullscreen(false)
                .map_err(|e| WindowError::Mode(e.to_string()))?;
            self.window.sync();
        }
        if mode != DisplayMode::Windowed || self.window.display_mode().is_some() {
            self.window
                .set_display_mode(native)
                .map_err(|e| WindowError::Mode(e.to_string()))?;
        }
        if mode == DisplayMode::Windowed {
            if self.window.is_maximized() {
                self.window.restore();
                self.window.sync();
            }
            self.window
                .set_size(width, height)
                .map_err(|e| WindowError::Mode(e.to_string()))?;
        } else {
            self.window
                .set_fullscreen(true)
                .map_err(|e| WindowError::Mode(e.to_string()))?;
        }
        // On asynchronous window systems the change is only requested above: wait (a bounded time) until it is in
        // force, so the next frame sees the new size.
        if !self.window.sync() {
            log::debug!("window: the size change is still pending");
        }
        self.mode = self.actual_mode();
        if self.mode != mode {
            return Err(WindowError::Mode(format!(
                "requested {mode:?}, received {:?}",
                self.mode
            )));
        }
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

    /// Shows `picture` as the system pointer over the window.
    pub fn set_pointer(&mut self, picture: &PointerPicture) -> Result<(), WindowError> {
        let fail = |e: sdl3::Error| WindowError::Pointer(e.to_string());
        let (w, h) = (picture.width, picture.height);
        if w == 0 || h == 0 || picture.bgra.len() != w as usize * h as usize * 4 {
            return Err(WindowError::Pointer("the picture has no pixels".into()));
        }
        let mut pixels = picture.bgra.clone();
        let surface =
            Surface::from_data(&mut pixels, w, h, w * 4, PixelFormat::BGRA32).map_err(fail)?;
        let cursor = Cursor::from_surface(&surface, picture.hot.0, picture.hot.1).map_err(fail)?;
        cursor.set();
        // The one before goes only now that it is out of use.
        self.pointer = Some(cursor);
        Ok(())
    }

    /// Keeps the free pointer inside the window (a full screen beside another display), or lets it leave.
    pub fn confine_pointer(&mut self, confine: bool) {
        if self.window.mouse_grab() != confine {
            self.window.set_mouse_grab(confine);
        }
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

/// What a key writes on the player's keyboard, as a capital. `None` for what the
/// window layer has no name for.
fn writes(scancode: u32) -> Option<char> {
    let place = Scancode::from_i32(scancode as i32)?;
    let none = sdl3::sys::keycode::SDL_KMOD_NONE;
    let code = Keycode::from_scancode(place, none, true)?.to_ll().0;
    let c = char::from_u32(code).filter(|c| *c > ' ')?;
    let mut capital = c.to_uppercase();
    (capital.len() == 1).then(|| capital.next()).flatten()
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
