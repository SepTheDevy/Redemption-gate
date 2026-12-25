//! The mouse pointer. In a window the system moves it, so it follows the hand even when a frame is late. The
//! painted one stays for pictures without a window, for the time a drag turns the camera, and as the fallback.
use super::super::{Gate, canvas::Canvas, interface::Mode};
use vtm_platform::{
    input::{Input, MouseButton},
    window::{PointerPicture, Window},
};

/// The pointer's box on the 720 line design area.
const SIZE: (i32, i32) = (23, 26);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Point,
    Attack,
    Use,
}
impl Kind {
    #[cfg(test)]
    pub const ALL: [Self; 3] = [Self::Point, Self::Attack, Self::Use];
    pub fn icon(self) -> &'static str {
        match self {
            Self::Point => "cursorDefault",
            Self::Attack => "cursorAttack",
            Self::Use => "cursorUse",
        }
    }
}

#[derive(Debug, Default)]
pub struct Pointer {
    /// What the last picture asked for. None while the whole interface is hidden.
    pub kind: Option<Kind>,
    /// The system shows the pointer, so the picture must not.
    system: bool,
    /// A window can take pointer pictures.
    window: bool,
    /// The kind and size the window has, and a new picture on its way to it.
    given: Option<(Kind, (i32, i32))>,
    fresh: Option<PointerPicture>,
    /// The window refused a picture once.
    refused: bool,
    shown: bool,
}
impl Pointer {
    /// The one place that chooses between the two pointers.
    fn by_system(&self, live: bool, real: bool, turning: bool) -> bool {
        // A drag that turns something needs the held mouse: it must not stop at the edge of the screen.
        live && real && !turning && !self.refused && self.given.is_some() && self.fresh.is_none()
    }
}

impl Canvas<'_> {
    /// The picture of one kind for the system. The canvas itself stays as it is.
    fn pointer_picture(&self, kind: Kind, (w, h): (i32, i32)) -> Option<PointerPicture> {
        let made = self.baked(kind.icon(), (w as u32, h as u32))?;
        // The system wants colours that are not yet weighted.
        let plain = |p: &[u8]| {
            let whole = |c: u8| (u32::from(c) * 255 / u32::from(p[3]).max(1)).min(255) as u8;
            [whole(p[2]), whole(p[1]), whole(p[0]), p[3]]
        };
        Some(PointerPicture {
            width: made.size.0,
            height: made.size.1,
            bgra: made.ink.chunks_exact(4).flat_map(plain).collect(),
            hot: (0, 0),
        })
    }
}

impl Gate {
    /// Draws the pointer, or makes its picture for the window when the system shows it.
    pub(in crate::gate) fn paint_pointer(&mut self, c: &mut Canvas) {
        let Some(kind) = self.hud.pointer.kind else {
            return;
        };
        if self.hud.pointer.window {
            let size = pointer_size(self.display.pixels.1, self.layout().size.1);
            if self.hud.pointer.given != Some((kind, size))
                && let Some(picture) = c.pointer_picture(kind, size)
            {
                self.hud.pointer.fresh = Some(picture);
                self.hud.pointer.given = Some((kind, size));
            }
        }
        if !self.hud.pointer.system {
            c.arrow(kind.icon());
        }
    }

    /// After each picture: hands the window its pointer and lets the mouse go or holds it. `live`: the Gate has
    /// the screen, not a film.
    pub(crate) fn follow_pointer(&mut self, w: &mut Window, input: &mut Input, live: bool) {
        let turning = input.button_down(MouseButton::Middle)
            || self.hud.spinning && input.button_down(MouseButton::Left);
        let real = input.config().real_input;
        let p = &mut self.hud.pointer;
        p.window = real && !p.refused;
        if let Some(picture) = p.fresh.take()
            && let Err(e) = w.set_pointer(&picture)
        {
            log::warn!("The game paints its own pointer. {e}");
            p.refused = true;
        }
        p.system = p.by_system(live, real, turning);
        let show = p.system && p.kind.is_some();
        if show != p.shown {
            w.show_cursor(show);
            p.shown = show;
        }
        let system = p.system;
        input.set_free(system);
        // A full screen keeps the pointer from slipping to a second display.
        w.confine_pointer(system && w.actual_mode() != Mode::Windowed.native());
    }
}

/// The pointer in window pixels, as large as the painted one.
fn pointer_size(pixels: u32, lines: u32) -> (i32, i32) {
    let scale = if pixels == 0 {
        1.
    } else {
        pixels as f32 / lines.max(1) as f32
    };
    let side = |n: i32| ((n as f32 * scale).round() as i32).clamp(12, 128);
    (side(SIZE.0), side(SIZE.1))
}

#[cfg(test)]
mod tests;
