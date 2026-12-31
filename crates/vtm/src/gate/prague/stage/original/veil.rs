//! The black and the flashes a script lays over the picture.
//!
//! The camera keeps them as the original does. The Gate draws its own interface, so it has to
//! lay them over the world itself.
use super::*;
use crate::gate::canvas::Canvas;

/// No script keeps the picture covered for longer. A forgotten fade must not end the game.
const LONGEST: u32 = 8_000;
/// Seconds in which a scene gets its light back.
const LIFT: f32 = 1.;
/// The red of a frenzy, as long as in the original. The fight stays visible.
const RED: u32 = 800;
const RED_PEAK: u32 = 150;

#[derive(Default)]
pub(in crate::gate) struct Veil {
    black: u32,
    flash: u32,
    colour: u32,
    /// How long nothing has moved.
    still: u32,
    talking: bool,
    /// What is left of the red.
    rage: u32,
}

impl Veil {
    /// The colours over the picture, the flash below the black.
    fn inks(&self, gentle: bool) -> [u32; 3] {
        let peak = if gentle { 96 } else { 255 };
        [
            (self.rage * RED_PEAK / RED * peak / 255) << 24 | 0x96_0a0a,
            (self.flash * peak / 255) << 24 | self.colour,
            self.black << 24,
        ]
    }

    /// Whether the picture has to be given back.
    fn forgotten(&self, scene: bool) -> bool {
        (self.black > 0 || self.flash > 0) && self.still > if scene { LONGEST } else { 0 }
    }
}

impl Gate {
    pub(super) fn follow_veil(&mut self, h: &Handle, dt: u32) {
        let Some((black, (flash, colour), idle)) = h.camera_do(|c| {
            let o = c.overlays();
            (o.fade_grey().unwrap_or(0), o.flash(), o.is_empty())
        }) else {
            return;
        };
        let leaving = self.reload.is_some();
        let talking = self.story.talk.is_some() || self.story.originals.closing.is_some();
        // The black at the end of a talk belongs to that talk and its closing scene.
        let over = self.story.originals.veil.talking && !talking;
        let scene = self.cinematic() && !over;
        let veil = &mut self.story.originals.veil;
        let rage = if scene {
            0
        } else {
            veil.rage.saturating_sub(dt)
        };
        *veil = Veil {
            rage,
            black: black.into(),
            flash: flash.clamp(0., 255.) as u32,
            colour: colour & 0xff_ffff,
            still: if idle { veil.still + dt } else { 0 },
            talking,
        };
        if leaving || !veil.forgotten(scene) {
            return;
        }
        veil.still = 0;
        // A talk that goes on in the dark gets its light back gently.
        if scene && black > 0 {
            let level = 255. - f32::from(black);
            h.camera_do(|c| c.add_fade(level, 255., LIFT, false));
            return;
        }
        veil.black = 0;
        veil.flash = 0;
        h.camera_do(|c| c.clear_all_effects());
    }

    /// Somebody loses control.
    pub(in crate::gate) fn redden(&mut self) {
        self.story.originals.veil.rage = RED;
    }

    pub(in crate::gate) fn script_veil(&self, c: &mut Canvas) {
        if self.lab.preview || self.panel != Panel::World {
            return;
        }
        for ink in self.story.originals.veil.inks(self.gentle_flashes()) {
            if ink >> 24 > 0 {
                c.rect(c.whole(), ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_covered_picture_comes_back() {
        let mut v = Veil {
            black: 255,
            still: 100,
            ..Default::default()
        };
        assert_eq!(v.inks(false)[1..], [0, 0xff00_0000]);
        assert!(v.forgotten(false) && !v.forgotten(true));
        v.still = LONGEST + 1;
        assert!(v.forgotten(true));
        v = Veil {
            flash: 255,
            colour: 0xff_ffff,
            ..Default::default()
        };
        assert_eq!(v.inks(false)[1], 0xffff_ffff);
        assert_eq!(v.inks(true)[1], 0x60ff_ffff);
        assert!(!v.forgotten(false));
    }

    #[test]
    fn a_frenzy_is_red_and_gentler_on_request() {
        let v = Veil {
            rage: RED,
            ..Default::default()
        };
        assert_eq!(v.inks(false)[0], 0x9696_0a0a);
        assert_eq!(v.inks(true)[0], 0x3896_0a0a);
        assert_eq!(Veil::default().inks(false)[0] >> 24, 0);
        assert!(!v.forgotten(false));
    }
}
