//! The mouse pointer. In a window the system moves it, so it follows the hand even when a frame is late. The
//! painted one stays for pictures without a window, for the time a drag turns the camera, and as the fallback.
use super::super::{Gate, Phase, SiteKind, canvas::Canvas, interface::Mode, prague};
use super::world::{Deed, Target};
use vtm_platform::{
    input::{Input, MouseButton},
    window::{PointerPicture, Window},
};

/// The pointer's box on the 720 line design area.
const SIZE: (i32, i32) = (23, 26);

/// What a press would do, as a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Point,
    Attack,
    Use,
    // Only the new screen tells these apart.
    Walk,
    Climb,
    Shoot,
    Talk,
    Take,
    Door,
    Magic,
    No,
    Drag,
}
impl Kind {
    #[cfg(test)]
    pub const ALL: [Self; 12] = [
        Self::Point,
        Self::Attack,
        Self::Use,
        Self::Walk,
        Self::Climb,
        Self::Shoot,
        Self::Talk,
        Self::Take,
        Self::Door,
        Self::Magic,
        Self::No,
        Self::Drag,
    ];
    /// The picture of the original game, for the old screen.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Attack => "cursorAttack",
            Self::Use => "cursorUse",
            _ => "cursorDefault",
        }
    }
}

/// One picture of the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shape {
    kind: Kind,
    /// Drawn here and not taken from the game.
    own: bool,
    /// The left button is held.
    down: bool,
}
impl Shape {
    /// Its number among the small pictures of the interface.
    fn key(self) -> u16 {
        0x4000 | (self.kind as u16) << 1 | u16::from(self.down)
    }
}

/// A shape at one size in window pixels.
type Drawn = (Shape, (i32, i32));

#[derive(Debug, Default)]
pub struct Pointer {
    /// What the last picture asked for. None while the whole interface is hidden.
    pub kind: Option<Kind>,
    /// The system shows the pointer, so the picture must not.
    system: bool,
    /// A window can take pointer pictures.
    window: bool,
    /// SDL cursor images use logical window units (points on Retina).
    window_height: u32,
    /// The kind and size the window has, and a new picture on its way to it.
    given: Option<Drawn>,
    fresh: Option<PointerPicture>,
    /// Pictures that were made before. Drawing one takes about a millisecond.
    made: Vec<(Drawn, PointerPicture)>,
    /// The left button is held.
    down: bool,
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
    fn pointer_picture(&self, shape: Shape, (w, h): (i32, i32)) -> Option<PointerPicture> {
        let (made, hot) = if shape.own {
            let hot = draw::tip(shape.kind).map(|v| (v * h as f32) as i32);
            (draw::picture(shape.kind, shape.down, h as u32), hot.into())
        } else {
            (self.baked(shape.kind.icon(), (w as u32, h as u32))?, (0, 0))
        };
        // The system wants colours that are not yet weighted.
        let plain = |p: &[u8]| {
            let whole = |c: u8| (u32::from(c) * 255 / u32::from(p[3]).max(1)).min(255) as u8;
            [whole(p[2]), whole(p[1]), whole(p[0]), p[3]]
        };
        Some(PointerPicture {
            width: made.size.0,
            height: made.size.1,
            bgra: made.ink.chunks_exact(4).flat_map(plain).collect(),
            hot,
        })
    }
}

impl Gate {
    /// What the pointer over the new screen says: what a press does there.
    pub(in crate::gate) fn pointer_kind(&self) -> Kind {
        if self.ui.carry.is_some() {
            return Kind::Drag;
        }
        let aim = self.hud.world.aim.as_deref();
        let own = matches!(self.phase, Phase::Explore | Phase::Player);
        let Some(aim) = aim.filter(|_| own && self.world_pointer().is_some()) else {
            return Kind::Point;
        };
        match (aim.on, aim.deed) {
            (Target::Nothing | Target::Friend(_), Deed::None) | (_, Deed::Lead) => Kind::Point,
            _ if aim.reason().is_some() => Kind::No,
            (_, Deed::None) => Kind::Point,
            (_, Deed::Walk) => Kind::Walk,
            (_, Deed::Climb) => Kind::Climb,
            (_, Deed::Strike(k)) if k.ranged() => Kind::Shoot,
            (_, Deed::Strike(_)) => Kind::Attack,
            (_, Deed::Power(_)) => Kind::Magic,
            (_, Deed::Talk) => Kind::Talk,
            (_, Deed::Take) => Kind::Take,
            (Target::Thing(i), Deed::Use) if self.is_door(i) => Kind::Door,
            (_, Deed::Use) => Kind::Use,
        }
    }
    fn is_door(&self, i: usize) -> bool {
        use prague::Visit::{Door, Passage};
        matches!(
            self.sites.get(i).map(|s| s.kind),
            Some(SiteKind::Prague(Door(_) | Passage(_)))
        )
    }

    /// Draws the pointer, or makes its picture for the window when the system shows it.
    pub(in crate::gate) fn paint_pointer(&mut self, c: &mut Canvas) {
        let own = self.new_screen();
        let p = &mut self.hud.pointer;
        let Some(kind) = p.kind else {
            return;
        };
        let shape = Shape {
            kind,
            own,
            down: own && p.down,
        };
        let size = pointer_size(self.hud.pointer.window_height, self.layout().size.1);
        let p = &mut self.hud.pointer;
        if p.window && p.given != Some((shape, size)) {
            let known = p.made.iter().find(|m| m.0 == (shape, size));
            let known = known.map(|m| m.1.clone());
            if known.is_none()
                && let Some(new) = c.pointer_picture(shape, size)
            {
                // Another size of the window makes the old ones useless.
                p.made.retain(|m| m.0.1 == size);
                p.made.push(((shape, size), new));
            }
            let last = || p.made.last().map(|m| m.1.clone());
            if let Some(picture) = known.or_else(last) {
                (p.fresh, p.given) = (Some(picture), Some((shape, size)));
            }
        }
        if !p.system {
            if own {
                let paint = |side| draw::picture(kind, shape.down, side).ink;
                c.own_arrow(shape.key(), draw::tip(kind), paint);
            } else {
                c.arrow(kind.icon());
            }
        }
    }

    /// After each picture: hands the window its pointer and lets the mouse go or holds it. `live`: the Gate has
    /// the screen, not a film.
    pub(crate) fn follow_pointer(&mut self, w: &mut Window, input: &mut Input, live: bool) {
        let turning = input.button_down(MouseButton::Middle)
            || self.hud.spinning && input.button_down(MouseButton::Left);
        let real = input.config().real_input;
        let p = &mut self.hud.pointer;
        p.down = input.button_down(MouseButton::Left);
        p.window = real && !p.refused;
        p.window_height = w.size().1;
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
        // Text the journal or its log copied.
        if let Some(text) = self.ui.screen.windows.journal.copy.take()
            && let Err(e) = vtm_platform::clip::Clipboard::set_text(&mut w.clipboard(), &text)
        {
            log::warn!("The text could not be copied. {e}");
        }
    }
}

/// The system pointer at the same apparent size as the painted one.
fn pointer_size(height: u32, lines: u32) -> (i32, i32) {
    let scale = if height == 0 {
        1.
    } else {
        height as f32 / lines.max(1) as f32
    };
    let side = |n: i32| ((n as f32 * scale).round() as i32).clamp(12, 128);
    (side(SIZE.0), side(SIZE.1))
}

mod draw;
#[cfg(test)]
mod tests;
