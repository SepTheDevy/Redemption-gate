//! Ahzra's lair: she steps out of nothing, and the rock behind her slides away when she is dead.
use super::*;

const AHZRA: usize = 43;
const ROCK: usize = 40;
/// Units a second, as in the original.
const SLIDES: f64 = 40.;
/// The render flag that takes a thing out of the picture.
const UNSEEN: i32 = 2;

impl Gate {
    /// Takes Ahzra out of the picture until the script calls for her, or puts her back in.
    ///
    /// Before the scene she stands where she always stood: hiding her there would change who can
    /// surprise whom.
    pub(in crate::gate) fn hide_ahzra(&self, h: &Handle, hidden: bool) {
        let Some(guid) = h.run(|r, _| r.guid(AHZRA)) else {
            return;
        };
        let things = hand::things(h);
        if hidden {
            things.set_render_flags(guid, UNSEEN);
        } else {
            things.clear_render_flags(guid, UNSEEN);
        }
    }

    /// The rock moves out of the wall first and then aside.
    pub(super) fn rock_tick(&mut self, h: &Handle) {
        if self.story.originals.rock
            && h.run(|r, _| {
                let there = !r.sim.is_moving(ROCK);
                if there {
                    r.sim.move_to_frame(ROCK, 2, SLIDES);
                }
                there
            }) == Some(true)
        {
            self.story.originals.rock = false;
        }
    }

    /// Sets the rock in motion.
    pub(in crate::gate) fn slide_rock(r: &mut Running) {
        r.sim.move_to_frame(ROCK, 1, SLIDES);
    }
}
