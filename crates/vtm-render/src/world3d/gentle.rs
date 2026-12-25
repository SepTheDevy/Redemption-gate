//! The failing lamps of the game for eyes that do not bear flashes. The curves in `styles.rs` switch a fluorescent
//! lamp on and off as often as they like, and the scripts see them as they are. What is shown of such a lamp here
//! sinks at most three times in any second, never goes out and takes a moment over each change.
//!
//! The sudden strokes of magic and gunfire obey the same number through `Flashes`.

use super::styles::StyleCurves;

/// The first of the three styles in question.
const FIRST: usize = 7;
/// Milliseconds between the beginnings of two dips, the length of the shortest and how long a change takes.
const APART: f32 = 340.;
const HELD: f32 = 140.;
const CHANGE: f32 = 90.;
/// Light that is left at the bottom of a dip.
const LEFT: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Dip {
    shown: f32,
    low: bool,
    since: f32,
}

/// What is shown of the styles 7, 8 and 9.
#[derive(Clone, Debug, PartialEq)]
pub struct Gentle([Dip; 3]);

impl Default for Gentle {
    fn default() -> Self {
        Self(
            [Dip {
                shown: 1.,
                low: false,
                since: APART,
            }; 3],
        )
    }
}

impl Gentle {
    /// Follows the curves by the same step of game time that took them where they are.
    pub fn advance(&mut self, dt_ms: u32, curves: &StyleCurves) {
        let dt = dt_ms as f32;
        for (i, dip) in self.0.iter_mut().enumerate() {
            let on = curves.value(FIRST + i).is_some_and(|v| v > 0.5);
            dip.since += dt;
            if dip.low && on && dip.since >= HELD {
                dip.low = false;
            } else if !dip.low && !on && dip.since >= APART {
                dip.low = true;
                dip.since = 0.;
            }
            let aim = if dip.low { LEFT } else { 1. };
            let step = dt / CHANGE * (1. - LEFT);
            dip.shown += (aim - dip.shown).clamp(-step, step);
        }
    }

    pub fn shown(&self) -> [f32; 3] {
        self.0.map(|d| d.shown)
    }
}

/// Flashes in full strength that begin within one second.
const AT_MOST: usize = 3;
const SECOND: u64 = 1000;
/// Flashes closer than this are one flash to the eye.
const TOGETHER: u64 = 40;

/// Remembers when bright strokes began, and says which of them may flash. The others have to be shown weaker and
/// slower. A stroke is known by the moment of game time in which it began, so it gets the same answer in every frame.
#[derive(Clone, Debug, Default)]
pub struct Flashes(Vec<Stroke>);

#[derive(Clone, Copy, Debug)]
struct Stroke {
    began: u64,
    full: bool,
    /// Whether the eye sees it as a flash of its own.
    counts: bool,
}

impl Flashes {
    pub fn allows(&mut self, began: u64) -> bool {
        if let Some(known) = self.0.iter().find(|s| s.began == began) {
            return known.full;
        }
        // Game time jumps back when a saved game is loaded.
        self.0.retain(|s| s.began.abs_diff(began) < 2 * SECOND);
        let near = |apart| move |s: &&Stroke| s.counts && s.began.abs_diff(began) < apart;
        let joins = self.0.iter().any(|s| near(TOGETHER)(&s));
        let full = joins || self.0.iter().filter(near(SECOND)).count() < AT_MOST;
        self.0.push(Stroke {
            began,
            full,
            counts: full && !joins,
        });
        full
    }
}

/// White is as bright as this in the colours of the scripts.
const WHITE: f32 = 255.;
/// Share of a flash over the whole picture that is left when it comes too soon after the others.
const FAINT: f32 = 0.35;

/// Follows the flashes that scripts throw over the whole picture. None of them is brighter than half white here, and
/// they count like any other stroke.
#[derive(Clone, Debug, Default)]
pub struct Glare {
    height: u8,
    rises: bool,
    began: u64,
}

impl Glare {
    /// What is shown at this moment of a flash with this colour, alpha first.
    pub fn shown(&mut self, now: u64, argb: [u8; 4], flashes: &mut Flashes) -> [u8; 4] {
        let height = argb[1..].iter().copied().max().unwrap_or(0);
        if height > self.height && !self.rises {
            self.began = now;
        }
        if height != self.height {
            self.rises = height > self.height;
        }
        self.height = height;
        // The brighter it is, the more it loses, so that it still swells and sinks.
        let share = WHITE / (WHITE + f32::from(height));
        let share = share
            * if flashes.allows(self.began) {
                1.
            } else {
                FAINT
            };
        argb.map(|c| (f32::from(c) * share) as u8)
    }
    /// Nothing lies over the picture.
    pub fn over(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_most_three_strokes_a_second_flash_in_full() {
        let mut flashes = Flashes::default();
        // A volley of ten shots a second, asked for again in later frames.
        let began: Vec<u64> = (0..40).map(|k| 500 + k * 96).collect();
        let full: Vec<u64> = began
            .iter()
            .copied()
            .filter(|&t| flashes.allows(t))
            .collect();
        assert!(full.len() >= 9);
        assert!(full.windows(4).all(|w| w[3] - w[0] >= SECOND));
        assert_eq!(flashes.allows(began[39]), full.contains(&began[39]));
        // Two bolts that strike at the same time are one flash.
        let mut flashes = Flashes::default();
        assert!([0, 10, 400, 420, 800].iter().all(|&t| flashes.allows(t)));
        assert!(!flashes.allows(950));
        assert!(flashes.allows(1100));
        // An older saved game starts from the beginning.
        assert!(flashes.allows(90_000) && flashes.allows(20));
    }

    #[test]
    fn a_flash_over_the_whole_picture_is_half_white_at_most() {
        let (mut glare, mut flashes) = (Glare::default(), Flashes::default());
        // Four white flashes within a second, each sinking over 200 milliseconds.
        let mut peaks = Vec::new();
        for start in [1000_u64, 1240, 1480, 1720] {
            let shown: Vec<u8> = (0..=10_u64)
                .map(|k| {
                    let c = (255 - k * 25) as u8;
                    glare.shown(start + k * 20, [c, c, c / 2, 0], &mut flashes)[1]
                })
                .collect();
            assert!(shown.windows(2).all(|w| w[1] < w[0]), "{shown:?}");
            peaks.push(shown[0]);
        }
        assert_eq!(peaks[..3], [127; 3]);
        assert!(peaks[3] < 50);
        // A weak one stays nearly as it is.
        glare.over();
        assert_eq!(glare.shown(9000, [20, 20, 20, 20], &mut flashes)[1], 18);
    }

    /// The generator of the C library the game was built with.
    fn draws() -> impl FnMut() -> u32 {
        let mut seed = 5_u32;
        move || {
            seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
            (seed >> 16) & 0x7fff
        }
    }

    #[test]
    fn a_failing_lamp_never_flashes_more_than_three_times_a_second() {
        for step in [7, 13, 40] {
            let (mut curves, mut gentle) = (StyleCurves::default(), Gentle::default());
            let mut rand = draws();
            let mut dips = [const { Vec::new() }; 3];
            let mut switched = 0;
            let mut was = (gentle.shown(), curves.value(9));
            let mut sinking = [false; 3];
            for frame in 0..120_000 / step {
                curves.advance(step, &mut rand);
                gentle.advance(step, &curves);
                let now = gentle.shown();
                for i in 0..3 {
                    assert!((LEFT - 1e-4..=1. + 1e-4).contains(&now[i]));
                    // No change is a jump.
                    assert!((now[i] - was.0[i]).abs() <= step as f32 / CHANGE);
                    let sinks = now[i] < was.0[i];
                    if sinks && !sinking[i] {
                        dips[i].push(frame * step);
                    }
                    sinking[i] = sinks;
                }
                switched += usize::from(curves.value(9) != was.1);
                was = (now, curves.value(9));
            }
            for times in &dips {
                assert!(times.len() > 20);
                assert!(times.windows(4).all(|w| w[3] - w[0] >= 1000));
            }
            // The lamp of the game is much wilder than that.
            assert!(switched / 2 > dips[2].len());
        }
    }

    #[test]
    fn a_softened_copy_leaves_the_curves_of_the_game_alone() {
        let curves = StyleCurves::default();
        let shown = curves.clone().softened(&Gentle::default());
        assert_eq!(curves.value(7), Some(0.));
        assert_eq!(shown.value(7), Some(1.));
        for style in (0..7).chain(10..super::super::styles::STYLES) {
            assert_eq!(curves.value(style), shown.value(style));
        }
    }
}
