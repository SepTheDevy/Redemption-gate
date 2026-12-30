//! Keyboard, mouse and text input as the game reads it.
//!
//! The game reads the keyboard as DirectInput key codes ([`Dik`]): a 256-key state plus buffered press / release
//! events without auto-repeat. It reads the mouse as a cursor position in game pixels, relative movement counts, a wheel
//! in 120-per-notch units and five buttons (left, right, middle, X1, X2), and typed text as single-byte Windows-1252
//! characters (including the control characters Backspace 8, Tab 9, Enter 13, Escape 27 and Ctrl+letter 1..26).
//!
//! Input reaches [`Input`] from two sources: the window backend's devices ([`Input::device`]) and scenario injection
//! ([`Input::inject`]). With `real_input` off (test mode, scenario format §3) device input is dropped and only
//! injected input is delivered.

pub mod dik;
pub mod mouse;
pub mod printed;

use std::collections::VecDeque;

pub use dik::Dik;
pub use mouse::{VIRTUAL_SIZE, Viewport, fit_rect, virtual_to_game, window_to_game};

use crate::cp1252;
use crate::trace::{Subsystem, Trace};

/// Mouse buttons in DirectInput order (button 0 = left, 1 = right, 2 = middle, 3 = X1, 4 = X2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

impl MouseButton {
    pub const ALL: [MouseButton; 5] = [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2,
    ];

    /// DirectInput button index 0..=4.
    pub const fn index(self) -> usize {
        match self {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            MouseButton::X1 => 3,
            MouseButton::X2 => 4,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            MouseButton::Left => "left",
            MouseButton::Right => "right",
            MouseButton::Middle => "middle",
            MouseButton::X1 => "x1",
            MouseButton::X2 => "x2",
        }
    }
}

/// Wheel units per notch (the Windows `WHEEL_DELTA`).
pub const WHEEL_DELTA: i32 = 120;

/// One buffered key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub dik: Dik,
    pub down: bool,
    /// Time stamp given by the caller that delivered the input (the engine clock).
    pub time_ms: u32,
    /// Sequence number shared by keyboard and mouse events (simultaneous mouse axis events share one).
    pub seq: u32,
}

/// What one buffered mouse event reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEventKind {
    /// Relative movement along x / y, in counts.
    MoveX(i32),
    MoveY(i32),
    /// Wheel movement in [`WHEEL_DELTA`] units; positive = away from the user.
    Wheel(i32),
    Button(MouseButton, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent {
    pub kind: MouseEventKind,
    pub time_ms: u32,
    pub seq: u32,
    /// The cursor when the event arrived: a fast hand is elsewhere by the time the frame reads the press.
    pub at: (i32, i32),
}

/// Movement accumulated since the last [`Input::take_mouse_delta`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct MouseDelta {
    pub dx: i32,
    pub dy: i32,
    pub dz: i32,
}

/// Drained buffered events and whether some were dropped because the buffer was full.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Drained<T> {
    pub events: Vec<T>,
    pub overflowed: bool,
}

/// Input as a device backend (SDL) reports it.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceInput {
    /// A key by SDL scancode (USB HID usage id). `repeat`: auto-repeat of a held key. `ctrl`: a Ctrl key is held.
    Key {
        scancode: u32,
        down: bool,
        repeat: bool,
        ctrl: bool,
    },
    /// Typed text (UTF-8, as the operating system's text input produced it).
    Text(String),
    /// Pointer motion: absolute position in window coordinates and relative motion in device counts.
    MouseMotion {
        x: f32,
        y: f32,
        xrel: f32,
        yrel: f32,
    },
    MouseButton {
        button: MouseButton,
        down: bool,
    },
    /// Wheel motion in notches (fractions for smooth wheels); positive = away from the user.
    Wheel {
        notches: f32,
    },
    /// The window lost the input focus: held keys and buttons are released, pending events are dropped.
    FocusLost,
}

/// Synthetic input from a scenario step (scenario format §7.2-§7.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Injection {
    /// Press or release a key.
    Key {
        dik: Dik,
        down: bool,
    },
    /// Character events for this text (each character converted to Windows-1252, `?` if it has no byte there).
    Text(String),
    /// One character event with this byte (control characters: Enter 13, Escape 27, Tab 9).
    Char(u8),
    /// Put the cursor at a point of the virtual 640 × 480 screen.
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseButton {
        button: MouseButton,
        down: bool,
    },
    /// Wheel notches; positive = away from the user.
    Wheel {
        notches: i32,
    },
    /// Relative mouse movement in device counts (scenario `mouse_motion`, `SCENARIO EXT`): the
    /// frame's mouse movement; what it does (cursor or camera) is decided when the frame reads it
    /// ([`Input::take_motion`], [`Input::take_relative`]).
    MouseMotion {
        dx: i32,
        dy: i32,
    },
}

/// Input settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputConfig {
    /// Deliver device input (`false` in test mode: only injected input).
    pub real_input: bool,
    /// The game resolution, the space of the cursor position.
    pub game_size: (u32, u32),
    /// Buffered events kept per device (keyboard / mouse); later events are dropped and the overflow is reported.
    pub buffer_len: usize,
    /// The performance overlay's key (engine extension, `perf hud` §2): a device press of F12 is counted
    /// for [`Input::take_overlay_presses`] and never reaches the game (no key state, no key event). Off in test mode
    /// and scenario runs, where F12 is an ordinary key.
    pub overlay_key: bool,
    /// Keep movement in the mouse event buffer as well as in the frame's sum. Off for a reader of the sum only: a
    /// fast mouse then cannot fill the buffer in a long frame and push a press out of it.
    pub buffer_moves: bool,
}

impl Default for InputConfig {
    fn default() -> Self {
        InputConfig {
            real_input: true,
            game_size: VIRTUAL_SIZE,
            buffer_len: 256,
            overlay_key: false,
            buffer_moves: true,
        }
    }
}

struct Buffer<T> {
    events: VecDeque<T>,
    cap: usize,
    overflowed: bool,
}

impl<T> Buffer<T> {
    fn new(cap: usize) -> Self {
        Buffer {
            events: VecDeque::new(),
            cap,
            overflowed: false,
        }
    }

    fn push(&mut self, e: T) {
        if self.events.len() < self.cap {
            self.events.push_back(e);
        } else {
            self.overflowed = true;
        }
    }

    fn drain(&mut self) -> Drained<T> {
        let overflowed = std::mem::take(&mut self.overflowed);
        Drained {
            events: self.events.drain(..).collect(),
            overflowed,
        }
    }

    fn clear(&mut self) {
        self.events.clear();
        self.overflowed = false;
    }
}

/// Whole counts of a fractional axis; the fraction is carried to the next motion.
fn take_whole(carry: &mut f32, delta: f32) -> i32 {
    if !delta.is_finite() {
        return 0;
    }
    *carry += delta;
    let whole = carry.trunc();
    *carry -= whole;
    // Per-event motion is far below i32's range; `as` saturates anyway.
    whole as i32
}

/// The input state of the game.
pub struct Input {
    config: InputConfig,
    viewport: Viewport,
    keys: [bool; 256],
    key_events: Buffer<KeyEvent>,
    chars: Buffer<u8>,
    mouse_events: Buffer<MouseEvent>,
    cursor: (i32, i32),
    buttons: [bool; 5],
    delta: MouseDelta,
    /// Unrounded relative motion while the middle button was down.
    middle_drag: [f32; 2],
    /// Injected relative movement not yet applied to the cursor.
    relative: (i32, i32),
    carry: (f32, f32, f32),
    focus_lost: bool,
    seq: u32,
    trace: Trace,
    /// The window holds the pointer (relative mouse mode): device movement moves the cursor by its counts, kept on
    /// the screen, instead of following the system pointer.
    captured: bool,
    /// The system moves the pointer ([`Input::set_free`]).
    free: bool,
    /// The cursor position in game pixels with its fraction.
    cursor_f: (f32, f32),
    /// The cursor has been placed by a device or injected movement.
    cursor_placed: bool,
    /// A look mode of the camera takes the mouse movement: device movement leaves the cursor where it is.
    look: bool,
    /// Device presses of the overlay key not yet taken ([`InputConfig::overlay_key`]).
    overlay_presses: u32,
}

impl Input {
    pub fn new(config: InputConfig) -> Self {
        let (w, h) = config.game_size;
        Input {
            config,
            viewport: Viewport::full(w, h),
            keys: [false; 256],
            key_events: Buffer::new(config.buffer_len),
            chars: Buffer::new(config.buffer_len),
            mouse_events: Buffer::new(config.buffer_len),
            free: false,
            cursor: (0, 0),
            buttons: [false; 5],
            delta: MouseDelta::default(),
            middle_drag: [0.; 2],
            relative: (0, 0),
            carry: (0.0, 0.0, 0.0),
            focus_lost: false,
            seq: 0,
            trace: Trace::off(),
            captured: false,
            cursor_f: (0.0, 0.0),
            cursor_placed: false,
            look: false,
            overlay_presses: 0,
        }
    }

    /// Whether the pointer should be held by the window (relative mouse mode): whenever device input is delivered.
    /// The game then draws and moves its own cursor and keeps it on the screen, so the cursor can rest on a screen
    /// edge (the follow camera's edge turn) and the look modes get every movement.
    pub fn wants_capture(&self) -> bool {
        self.config.real_input && !self.free
    }

    /// Leaves the pointer to the system (`true`): the window shows a real mouse cursor and does not hold it.
    pub fn set_free(&mut self, free: bool) {
        self.free = free;
    }

    /// The window holds the pointer from now on (`true`) or releases it. A cursor that was never placed starts at
    /// the centre of the screen.
    pub fn set_captured(&mut self, captured: bool) {
        if captured == self.captured {
            return;
        }
        self.captured = captured;
        if captured {
            if !self.cursor_placed {
                let (w, h) = self.config.game_size;
                self.cursor = (
                    i32::try_from(w / 2).unwrap_or(0),
                    i32::try_from(h / 2).unwrap_or(0),
                );
                self.cursor_placed = true;
            }
            self.cursor_f = (self.cursor.0 as f32, self.cursor.1 as f32);
        }
        self.trace
            .emit(Subsystem::Input, "capture", || format!("on={captured}"));
    }

    /// Whether the window holds the pointer.
    pub fn captured(&self) -> bool {
        self.captured
    }

    /// A camera look mode takes the mouse movement: while set, device movement does
    /// not move a captured cursor.
    pub fn set_look(&mut self, look: bool) {
        self.look = look;
    }

    /// The window position (window coordinates) of the cursor: the inverse of the viewport mapping, at the centre
    /// of the cursor's game pixel.
    pub fn cursor_in_window(&self) -> (f32, f32) {
        let (w, h) = self.config.game_size;
        let axis = |c: i32, origin: f32, extent: f32, size: u32| {
            origin + (c as f32 + 0.5) * extent / size.max(1) as f32
        };
        (
            axis(self.cursor.0, self.viewport.x, self.viewport.width, w),
            axis(self.cursor.1, self.viewport.y, self.viewport.height, h),
        )
    }

    pub fn set_trace(&mut self, trace: Trace) {
        self.trace = trace;
    }

    pub fn config(&self) -> InputConfig {
        self.config
    }

    /// Change the game resolution (a display mode change at run time, `menus` §10.4.3). The cursor stays at
    /// the same place of the picture: the centre of its pixel is scaled by the new size over the old one in each axis
    /// (so the same virtual-screen position), kept on the screen. A viewport that covered the whole old game size (no window
    /// maps the pointer) covers the whole new one.
    pub fn set_game_size(&mut self, width: u32, height: u32) {
        let old = self.config.game_size;
        self.config.game_size = (width, height);
        let scale = |c: f32, from: u32, to: u32| -> f32 {
            // The centre of the cursor's pixel, scaled.
            let c = if from == 0 {
                c
            } else {
                (c + 0.5) * to as f32 / from as f32
            };
            c.clamp(0.0, to.saturating_sub(1) as f32)
        };
        // The fraction is kept only while captured; otherwise the whole position is scaled.
        let from = if self.captured {
            self.cursor_f
        } else {
            (self.cursor.0 as f32, self.cursor.1 as f32)
        };
        self.cursor_f = (scale(from.0, old.0, width), scale(from.1, old.1, height));
        self.cursor = (
            self.cursor_f.0.floor() as i32,
            self.cursor_f.1.floor() as i32,
        );
        if self.viewport == Viewport::full(old.0, old.1) {
            self.viewport = Viewport::full(width, height);
        }
    }

    /// The part of the window showing the game image (window coordinates), for mapping pointer positions.
    pub fn set_viewport(&mut self, viewport: Viewport) {
        self.viewport = viewport;
    }

    // ---- delivery

    /// Input from a device backend; dropped when `real_input` is off.
    pub fn device(&mut self, input: DeviceInput, time_ms: u32) {
        if !self.config.real_input {
            return;
        }
        match input {
            DeviceInput::Key {
                scancode,
                down,
                repeat,
                ctrl,
            } => {
                if let Some(dik) = dik::from_scancode(scancode) {
                    if self.config.overlay_key && dik == Dik::F12 {
                        // The overlay's toggle consumes the key.
                        if down && !repeat {
                            self.overlay_presses = self.overlay_presses.saturating_add(1);
                        }
                        return;
                    }
                    if !repeat {
                        self.set_key(dik, down, time_ms, "device");
                    }
                    if down {
                        // The character a key press makes that the system's text input leaves out.
                        if let Some(ch) = control_char(dik, ctrl) {
                            self.push_char(ch, "device");
                        }
                    }
                }
            }
            DeviceInput::Text(text) => {
                for b in cp1252::encode(&text) {
                    self.push_char(b, "device");
                }
            }
            DeviceInput::MouseMotion { x, y, xrel, yrel } => {
                if !self.captured {
                    self.cursor = window_to_game(x, y, self.viewport, self.config.game_size);
                    self.cursor_f =
                        mouse::place_in_game(x, y, self.viewport, self.config.game_size);
                } else if !self.look {
                    self.move_captured(xrel, yrel);
                }
                self.cursor_placed = true;
                self.drag_motion(xrel, yrel);
                let dx = take_whole(&mut self.carry.0, xrel);
                let dy = take_whole(&mut self.carry.1, yrel);
                self.push_motion(dx, dy, time_ms, "device");
            }
            DeviceInput::MouseButton { button, down } => {
                self.set_button(button, down, time_ms, "device")
            }
            DeviceInput::Wheel { notches } => {
                let dz = take_whole(&mut self.carry.2, notches * WHEEL_DELTA as f32);
                self.push_wheel(dz, time_ms, "device");
            }
            DeviceInput::FocusLost => self.release_all(),
        }
    }

    /// Synthetic input from a scenario; always delivered.
    pub fn inject(&mut self, injection: Injection, time_ms: u32) {
        match injection {
            Injection::Key { dik, down } => self.set_key(dik, down, time_ms, "inject"),
            Injection::Text(text) => {
                for b in cp1252::encode(&text) {
                    self.push_char(b, "inject");
                }
            }
            Injection::Char(b) => self.push_char(b, "inject"),
            Injection::MouseMove { x, y } => {
                let to = virtual_to_game(x, y, self.config.game_size);
                let (dx, dy) = (to.0 - self.cursor.0, to.1 - self.cursor.1);
                self.cursor = to;
                self.cursor_f = (to.0 as f32, to.1 as f32);
                self.cursor_placed = true;
                self.drag_motion(dx as f32, dy as f32);
                self.push_motion(dx, dy, time_ms, "inject");
            }
            Injection::MouseButton { button, down } => {
                self.set_button(button, down, time_ms, "inject")
            }
            Injection::Wheel { notches } => {
                self.push_wheel(notches.saturating_mul(WHEEL_DELTA), time_ms, "inject")
            }
            Injection::MouseMotion { dx, dy } => {
                self.drag_motion(dx as f32, dy as f32);
                self.push_motion(dx, dy, time_ms, "inject");
                self.relative.0 = self.relative.0.saturating_add(dx);
                self.relative.1 = self.relative.1.saturating_add(dy);
            }
        }
    }

    fn next_seq(&mut self) -> u32 {
        self.seq = self.seq.wrapping_add(1);
        self.seq
    }

    fn set_key(&mut self, dik: Dik, down: bool, time_ms: u32, src: &'static str) {
        let slot = &mut self.keys[usize::from(dik.code())];
        if *slot == down {
            return;
        }
        *slot = down;
        let seq = self.next_seq();
        self.key_events.push(KeyEvent {
            dik,
            down,
            time_ms,
            seq,
        });
        self.trace.emit(Subsystem::Input, "key", || {
            format!("src={src} dik={dik} down={}", u8::from(down))
        });
    }

    fn push_char(&mut self, ch: u8, src: &'static str) {
        self.chars.push(ch);
        self.trace
            .emit(Subsystem::Input, "char", || format!("src={src} ch={ch}"));
    }

    /// Moves the captured cursor by a device movement in window units, scaled as the viewport scales the game
    /// image (the same speed as the system pointer over the image), kept on the screen.
    fn move_captured(&mut self, xrel: f32, yrel: f32) {
        let (w, h) = self.config.game_size;
        let axis = |pos: f32, rel: f32, extent: f32, size: u32| -> f32 {
            if !rel.is_finite() || extent <= 0.0 || size == 0 {
                return pos;
            }
            (pos + rel * size as f32 / extent).clamp(0.0, (size - 1) as f32)
        };
        self.cursor_f = (
            axis(self.cursor_f.0, xrel, self.viewport.width, w),
            axis(self.cursor_f.1, yrel, self.viewport.height, h),
        );
        // In range: the clamp above keeps both below the game size.
        self.cursor = (
            self.cursor_f.0.floor() as i32,
            self.cursor_f.1.floor() as i32,
        );
    }

    fn drag_motion(&mut self, x: f32, y: f32) {
        if self.button_down(MouseButton::Middle) && x.is_finite() && y.is_finite() {
            self.middle_drag[0] += x;
            self.middle_drag[1] += y;
        }
    }

    fn push_motion(&mut self, dx: i32, dy: i32, time_ms: u32, src: &'static str) {
        let (cx, cy) = self.cursor;
        self.trace.emit(Subsystem::Input, "mouse_move", || {
            format!("src={src} x={cx} y={cy} dx={dx} dy={dy}")
        });
        if dx == 0 && dy == 0 {
            return;
        }
        let seq = self.next_seq();
        let buffered = self.config.buffer_moves;
        if dx != 0 && buffered {
            self.mouse_events.push(MouseEvent {
                kind: MouseEventKind::MoveX(dx),
                time_ms,
                seq,
                at: self.cursor,
            });
        }
        if dy != 0 && buffered {
            self.mouse_events.push(MouseEvent {
                kind: MouseEventKind::MoveY(dy),
                time_ms,
                seq,
                at: self.cursor,
            });
        }
        self.delta.dx = self.delta.dx.saturating_add(dx);
        self.delta.dy = self.delta.dy.saturating_add(dy);
    }

    fn push_wheel(&mut self, dz: i32, time_ms: u32, src: &'static str) {
        if dz == 0 {
            return;
        }
        let seq = self.next_seq();
        self.mouse_events.push(MouseEvent {
            kind: MouseEventKind::Wheel(dz),
            time_ms,
            seq,
            at: self.cursor,
        });
        self.delta.dz = self.delta.dz.saturating_add(dz);
        self.trace
            .emit(Subsystem::Input, "wheel", || format!("src={src} dz={dz}"));
    }

    fn set_button(&mut self, button: MouseButton, down: bool, time_ms: u32, src: &'static str) {
        let slot = &mut self.buttons[button.index()];
        if *slot == down {
            return;
        }
        *slot = down;
        let seq = self.next_seq();
        self.mouse_events.push(MouseEvent {
            kind: MouseEventKind::Button(button, down),
            time_ms,
            seq,
            at: self.cursor,
        });
        self.trace.emit(Subsystem::Input, "button", || {
            format!("src={src} button={} down={}", button.name(), u8::from(down))
        });
    }

    /// Focus loss: every key and button reads as up, pending events and movement are dropped, and
    /// [`Input::take_focus_lost`] reports it once.
    pub fn release_all(&mut self) {
        self.keys = [false; 256];
        self.buttons = [false; 5];
        self.key_events.clear();
        self.chars.clear();
        self.mouse_events.clear();
        self.delta = MouseDelta::default();
        self.middle_drag = [0.; 2];
        self.relative = (0, 0);
        self.carry = (0.0, 0.0, 0.0);
        self.look = false;
        self.focus_lost = true;
        self.trace
            .emit(Subsystem::Input, "focus_lost", || "-".into());
    }

    // ---- reading

    /// Whether a key is held.
    pub fn key_down(&self, dik: Dik) -> bool {
        self.keys[usize::from(dik.code())]
    }

    /// The whole keyboard state, indexed by DIK code.
    pub fn keyboard(&self) -> &[bool; 256] {
        &self.keys
    }

    /// The device presses of the overlay key since the last call ([`InputConfig::overlay_key`]; always 0 without it).
    pub fn take_overlay_presses(&mut self) -> u32 {
        std::mem::take(&mut self.overlay_presses)
    }

    /// The buffered key events since the last call.
    pub fn take_key_events(&mut self) -> Drained<KeyEvent> {
        self.key_events.drain()
    }

    /// The typed characters (Windows-1252 bytes) since the last call.
    pub fn take_chars(&mut self) -> Drained<u8> {
        self.chars.drain()
    }

    /// The buffered mouse events since the last call.
    pub fn take_mouse_events(&mut self) -> Drained<MouseEvent> {
        self.mouse_events.drain()
    }

    /// The buffered key events, left in the buffer (a reader that runs before the one that drains them).
    pub fn key_events(&self) -> impl Iterator<Item = &KeyEvent> {
        self.key_events.events.iter()
    }

    /// The buffered mouse events, left in the buffer (a reader that runs before the one that drains them).
    pub fn mouse_events(&self) -> impl Iterator<Item = &MouseEvent> {
        self.mouse_events.events.iter()
    }

    /// The movement since the last call.
    pub fn take_mouse_delta(&mut self) -> MouseDelta {
        self.take_mouse_and_drag().0
    }

    /// Return the ordinary whole counts plus only the part dragged with the
    /// middle button. A frame can include movement on either side of a click.
    pub fn take_mouse_and_drag(&mut self) -> (MouseDelta, [f32; 2]) {
        (
            std::mem::take(&mut self.delta),
            std::mem::take(&mut self.middle_drag),
        )
    }

    /// The movement since the last take, without taking it.
    pub fn mouse_delta(&self) -> MouseDelta {
        self.delta
    }

    /// Takes the frame's mouse movement for another use than the cursor (the camera's mouse look and head look,
    /// `camera` §6.7, §6.9): the movement events, the x / y movement and the injected relative movement
    /// are dropped (buttons and the wheel stay); returns the x / y movement.
    pub fn take_motion(&mut self) -> (i32, i32) {
        let (dx, dy) = (self.delta.dx, self.delta.dy);
        self.delta.dx = 0;
        self.delta.dy = 0;
        self.middle_drag = [0.; 2];
        self.relative = (0, 0);
        self.mouse_events
            .events
            .retain(|e| !matches!(e.kind, MouseEventKind::MoveX(_) | MouseEventKind::MoveY(_)));
        (dx, dy)
    }

    /// Takes the injected relative movement that still has to move the cursor (scenario `mouse_motion` with no
    /// look key held: the cursor moves as by `mouse_move`, but relative).
    /// The device cursor moves with it, kept on the screen.
    pub fn take_relative(&mut self) -> (i32, i32) {
        let (dx, dy) = std::mem::take(&mut self.relative);
        let (w, h) = self.config.game_size;
        let max = |s: u32| i32::try_from(s.saturating_sub(1)).unwrap_or(i32::MAX);
        self.cursor = (
            self.cursor.0.saturating_add(dx).clamp(0, max(w)),
            self.cursor.1.saturating_add(dy).clamp(0, max(h)),
        );
        self.cursor_f = (self.cursor.0 as f32, self.cursor.1 as f32);
        (dx, dy)
    }

    /// The cursor position in game pixels.
    pub fn cursor(&self) -> (i32, i32) {
        self.cursor
    }

    /// The place of the cursor in the picture, 0 to 1 in each direction, as exact as the window tells it.
    pub fn cursor_share(&self) -> (f32, f32) {
        let (w, h) = self.config.game_size;
        (
            self.cursor_f.0 / w.max(1) as f32,
            self.cursor_f.1 / h.max(1) as f32,
        )
    }

    pub fn button_down(&self, button: MouseButton) -> bool {
        self.buttons[button.index()]
    }

    /// True once after each focus loss.
    pub fn take_focus_lost(&mut self) -> bool {
        std::mem::take(&mut self.focus_lost)
    }
}

#[test]
fn drag_between_frames_excludes_motion_before_press_and_after_release() {
    let mut input = Input::new(InputConfig::default());
    let motion = |xrel| DeviceInput::MouseMotion {
        x: 8.,
        y: 1.,
        xrel,
        yrel: 0.,
    };
    let middle = |down| DeviceInput::MouseButton {
        button: MouseButton::Middle,
        down,
    };
    for event in [
        motion(5.),
        middle(true),
        motion(0.5),
        middle(false),
        motion(3.),
    ] {
        input.device(event, 1);
    }
    let (counts, drag) = input.take_mouse_and_drag();
    assert_eq!((counts.dx, drag), (8, [0.5, 0.]));
    assert_eq!(input.take_mouse_and_drag(), Default::default());
}

/// The character a key press produces beyond the system's text input (the control characters a Windows window gets
/// as character messages): Backspace 8 (Ctrl: 127), Tab 9 (Ctrl: none), Enter 13 (Ctrl: 10), Escape 27,
/// Ctrl+letter 1..=26.
pub fn control_char(dik: Dik, ctrl: bool) -> Option<u8> {
    const LETTERS: &[(Dik, u8)] = &[
        (Dik::A, b'A'),
        (Dik::B, b'B'),
        (Dik::C, b'C'),
        (Dik::D, b'D'),
        (Dik::E, b'E'),
        (Dik::F, b'F'),
        (Dik::G, b'G'),
        (Dik::H, b'H'),
        (Dik::I, b'I'),
        (Dik::J, b'J'),
        (Dik::K, b'K'),
        (Dik::L, b'L'),
        (Dik::M, b'M'),
        (Dik::N, b'N'),
        (Dik::O, b'O'),
        (Dik::P, b'P'),
        (Dik::Q, b'Q'),
        (Dik::R, b'R'),
        (Dik::S, b'S'),
        (Dik::T, b'T'),
        (Dik::U, b'U'),
        (Dik::V, b'V'),
        (Dik::W, b'W'),
        (Dik::X, b'X'),
        (Dik::Y, b'Y'),
        (Dik::Z, b'Z'),
    ];
    match dik {
        Dik::BACK => Some(if ctrl { 0x7F } else { 0x08 }),
        Dik::TAB => (!ctrl).then_some(0x09),
        Dik::RETURN | Dik::NUMPADENTER => Some(if ctrl { 0x0A } else { 0x0D }),
        Dik::ESCAPE => Some(0x1B),
        _ if ctrl => LETTERS
            .iter()
            .find(|(d, _)| *d == dik)
            .map(|(_, l)| l - b'A' + 1),
        _ => None,
    }
}
