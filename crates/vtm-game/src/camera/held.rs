//! The last picture of a film. A scene often goes on for a moment between two films: a conversation is over, and the
//! ride, the fall or the next conversation has yet to begin. The camera of play has no business in between, so the
//! picture stays on the screen.

use super::{Camera, CameraMode, CameraWorld, Focus, director};

/// The picture that stays, as the camera drew it when its film ended. The lens itself simply does not move.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    /// The take it belongs to, and how long that has been on the screen.
    take: Option<(director::Take, f32)>,
    /// The horizontal view in degrees as it was drawn.
    pub(super) fov: f32,
    /// The same before the shape of the display was taken into account.
    pub(super) lens: f32,
    pub(super) focus: Option<Focus>,
}

/// Where the picture on the screen comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The camera of play.
    #[default]
    World,
    /// A take of the director.
    Take,
    /// An original camera track.
    Track,
    /// The original's view of two people.
    Pair,
    /// The last picture of a film that is over.
    Held,
    /// A scene has the camera and has not said yet what to film.
    Still,
}

impl Camera {
    /// The end of a film inside a scene. The camera goes back to the party as with [`Camera::release`], yet the last
    /// picture stays on the screen until the next film begins or somebody [lets go](Camera::let_go) of it.
    pub fn part(&mut self, world: &dyn CameraWorld) {
        if !matches!(self.mode, CameraMode::Path | CameraMode::Shot) {
            return;
        }
        let last = Held {
            take: self.take(),
            fov: self.fov(),
            lens: self.fov,
            focus: self.focus(),
        };
        let sector = self.sector;
        self.release(world);
        self.sector = sector;
        self.held = Some(last);
    }

    /// The scene is over: the view of the party again.
    pub fn let_go(&mut self, world: &dyn CameraWorld) {
        if self.held.take().is_some() {
            self.sector_of_target(world);
        }
    }

    /// Whether the last picture of a film is still on the screen.
    pub fn holds(&self) -> bool {
        self.held().is_some()
    }

    /// The take on the screen and how long it has been there, also when its film is over.
    pub fn on_screen(&self) -> Option<(director::Take, f32)> {
        self.take().or_else(|| self.held()?.take)
    }

    pub fn source(&self) -> Source {
        match self.mode {
            CameraMode::Shot if self.shot.film.runs() => Source::Take,
            CameraMode::Shot if self.shot.active.is_some() => Source::Pair,
            CameraMode::Shot => Source::Still,
            CameraMode::Path => Source::Track,
            _ if self.holds() => Source::Held,
            _ => Source::World,
        }
    }

    pub(super) fn held(&self) -> Option<&Held> {
        (self.held.as_ref()).filter(|_| self.mode == CameraMode::Follow)
    }

    /// One more frame of the picture that stays.
    pub(super) fn hold(&mut self, ms: f32) {
        if let Some((_, age)) = self.held.as_mut().and_then(|h| h.take.as_mut()) {
            *age += ms;
        }
    }
}
