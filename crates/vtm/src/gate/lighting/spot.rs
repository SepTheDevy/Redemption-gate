//! A place in a level where the detached tour takes a picture. The party stands there as after an arrival, and the
//! camera of play looks at it from the wanted side.
use super::*;
use vtm_game::camera::Framing;

/// The camera of play looks this many degrees to the left of the party's leader when a level begins.
pub(in crate::gate) const TURN: f32 = 33.;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::gate) struct Spot {
    /// The floor below the leader.
    pub at: Pos,
    /// Where the camera looks: 0 is along the second axis of the level, 90 against the first.
    pub heading: f32,
    /// How far the lens is away in game units and how many degrees it looks down, both as in play when missing.
    pub distance: Option<f32>,
    pub pitch: Option<f32>,
    /// A lens that stands free in the room, with its own heading and angle.
    pub eye: Option<(Pos, f32, f32)>,
}

impl Lab {
    /// The preview shows whole rooms. From a spot the hero's sight has its limits, as in play.
    pub fn overview(&self) -> bool {
        self.preview && self.spot.as_ref().is_none_or(|s| s.eye.is_some())
    }
    /// Where the camera of the tour looks, if it stands at a spot.
    pub fn heading(&self) -> Option<f32> {
        self.spot.as_ref().map(|s| s.heading)
    }
    pub fn stand(&mut self, spot: Spot) {
        self.spot = Some(spot);
        self.reset_camera = true;
    }
}

impl Gate {
    /// Hold the camera at the spot the tour asked for. The first frame there moves the party.
    pub(super) fn spot_camera(&mut self, h: &Handle, orbit: [f32; 2], wheel: f32, dt: u32) {
        let Some(spot) = self.lab.spot.clone() else {
            return;
        };
        let reset = std::mem::take(&mut self.lab.reset_camera);
        if reset {
            self.gather_at(h, spot.at, spot.heading - TURN);
        }
        h.run(|r, _| {
            let camera = &mut r.camera;
            camera.set_mines_viewport(self.target_size(), 0.);
            if let Some((eye, yaw, down)) = spot.eye {
                camera.frame_free(eye, yaw, down);
                return;
            }
            if reset {
                camera.frame_spot(spot.heading, spot.distance, spot.pitch);
            }
            // A shallow angle that was asked for may look above the horizon's limit indoors.
            let shallow = self.lab.place.prague_day() || spot.pitch.is_some();
            camera.tactical_view([0.; 3], orbit, wheel, dt, shallow, Framing::Follow);
        });
    }

    /// The leader stands on the floor nearest to `at`, the companions around them.
    fn gather_at(&mut self, h: &Handle, at: Pos, yaw: f32) {
        let (cell, start) = self.map.locate(at);
        for i in 0..self.team() {
            let (cell, at) = if i == HERO {
                (cell, start)
            } else {
                self.free_beside(start, i, None)
            };
            let u = &mut self.units[i];
            (u.cell, u.at) = (cell, at);
            h.on(u.id, |r, k, _| world::place(r, k, at));
            h.set_yaw(u.id, yaw.rem_euclid(360.));
        }
    }
}
