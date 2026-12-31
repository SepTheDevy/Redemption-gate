//! Dev Null's visitors leave through the window.
use super::*;

const WINDOW: usize = 10;
/// The sash rises 48 units. It hurries, because the picture is dark after 0.9 s.
const SPEED: f64 = 60.;

impl Gate {
    /// Opens the window and climbs out while the picture fades.
    pub(in crate::gate) fn climb_out(&mut self, h: &Handle, to: Room) {
        let mut exits = self.campaign.journey.room.exits();
        let Some((_, _, arrival)) = exits.find(|(_, dest, _)| *dest == to) else {
            return;
        };
        let sash = h.run(|r, _| {
            r.sim.move_to_frame(WINDOW, 1, SPEED);
            r.sim.things[WINDOW].pos.map(|v| v as f32)
        });
        if let Some(at) = sash {
            self.opening_sound("devNull_openWindow", at, 0.5);
        }
        self.story.road = Some((0, Box::new(self.snapshot().enter(to, arrival))));
    }
}
