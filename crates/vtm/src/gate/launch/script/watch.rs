//! Stands beside the painting of the interface while a script runs. It times
//! every picture and finds the first one that answers an input.
use crate::present::UiImages;
use render::ui2d::Corner;
use std::cell::RefCell;
use std::time::{Duration, Instant};

#[derive(Default)]
enum Look {
    #[default]
    Off,
    /// Learns which shapes change by themselves, such as a pulsing frame.
    Calm { base: Vec<Corner>, busy: Vec<bool> },
    /// Compares every picture with the last calm one.
    Alert {
        base: Vec<Corner>,
        busy: Vec<bool>,
        since: Instant,
        frames: u32,
        first: Option<Change>,
    },
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Change {
    pub frame: u32,
    pub after: Duration,
    pub shapes: usize,
}
#[derive(Default)]
struct Watch {
    on: bool,
    /// Each picture alone, and with everything until the graphics card has it.
    costs: (Vec<Duration>, Vec<Duration>),
    look: Look,
}
thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// The one hook in the interface. Without a script it only calls the painter.
pub(in crate::gate) fn painted(
    assets: &mut UiImages,
    paint: impl FnOnce(&mut UiImages) -> bool,
) -> bool {
    if !WATCH.with_borrow(|w| w.on) {
        return paint(assets);
    }
    let start = Instant::now();
    let shown = paint(assets);
    let corners = assets.kit().0.frame.corners();
    note(start.elapsed(), shown.then_some(corners));
    shown
}
fn note(took: Duration, corners: Option<&[Corner]>) {
    WATCH.with_borrow_mut(|w| {
        w.costs.0.push(took);
        if let Some(now) = corners {
            w.look.see(now);
        }
    });
}
/// Runs from the start of the painting until it is dropped, after the last
/// draw call of the interface. Nothing without a script.
pub(crate) struct Whole(Option<Instant>);
pub(crate) fn whole() -> Whole {
    Whole(WATCH.with_borrow(|w| w.on).then(Instant::now))
}
impl Drop for Whole {
    fn drop(&mut self) {
        if let Some(start) = self.0 {
            WATCH.with_borrow_mut(|w| w.costs.1.push(start.elapsed()));
        }
    }
}
impl Look {
    fn see(&mut self, now: &[Corner]) {
        match self {
            Self::Off => {}
            Self::Calm { base, busy } => {
                if base.len() != now.len() {
                    *base = now.to_vec();
                    *busy = vec![false; now.len().div_ceil(4)];
                    return;
                }
                for (i, (a, b)) in base.chunks(4).zip(now.chunks(4)).enumerate() {
                    busy[i] |= a != b;
                }
                base.copy_from_slice(now);
            }
            Self::Alert {
                base,
                busy,
                since,
                frames,
                first,
            } => {
                *frames += 1;
                if first.is_some() {
                    return;
                }
                let shapes = if base.len() == now.len() {
                    base.chunks(4)
                        .zip(now.chunks(4))
                        .zip(busy)
                        .filter(|((a, b), busy)| !**busy && a != b)
                        .count()
                } else {
                    now.len().div_ceil(4)
                };
                if shapes > 0 {
                    *first = Some(Change {
                        frame: *frames,
                        after: since.elapsed(),
                        shapes,
                    });
                }
            }
        }
    }
}
pub(super) fn turn(on: bool) {
    WATCH.with_borrow_mut(|w| {
        *w = Watch {
            on,
            ..Default::default()
        }
    });
}
pub(super) fn clear_costs() {
    WATCH.with_borrow_mut(|w| w.costs = Default::default());
}
pub(super) fn costs() -> (Vec<Duration>, Vec<Duration>) {
    WATCH.with_borrow(|w| w.costs.clone())
}
pub(super) fn calm() {
    WATCH.with_borrow_mut(|w| {
        w.look = Look::Calm {
            base: vec![],
            busy: vec![],
        }
    });
}
/// Starts the clock. Call it right before the input is sent.
pub(super) fn alert() {
    WATCH.with_borrow_mut(|w| {
        if let Look::Calm { base, busy } = std::mem::take(&mut w.look) {
            w.look = Look::Alert {
                base,
                busy,
                since: Instant::now(),
                frames: 0,
                first: None,
            };
        }
    });
}
pub(super) fn change() -> Option<Change> {
    WATCH.with_borrow(|w| match &w.look {
        Look::Alert { first, .. } => *first,
        _ => None,
    })
}
pub(super) fn relax() {
    WATCH.with_borrow_mut(|w| w.look = Look::Off);
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::ui2d::UiFrame;
    fn show(red: [u32; 2]) {
        let _whole = whole();
        if !WATCH.with_borrow(|w| w.on) {
            return;
        }
        let mut f = UiFrame::default();
        f.begin((20, 20));
        for (n, red) in red.into_iter().enumerate() {
            f.rect([n as f32 * 9., 0., 5., 5.], 0xff00_0000 | red << 16);
        }
        note(Duration::ZERO, Some(f.corners()));
    }
    #[test]
    fn a_response_ignores_shapes_that_move_by_themselves() {
        turn(true);
        calm();
        (1..4).for_each(|i| show([i, 7]));
        alert();
        show([9, 7]);
        assert!(change().is_none());
        show([1, 8]);
        let c = change().unwrap();
        assert_eq!((c.frame, c.shapes), (2, 1));
        let (paint, all) = costs();
        assert_eq!((paint.len(), all.len()), (5, 5));
        assert!(paint.iter().zip(&all).all(|(p, a)| p <= a));
        clear_costs();
        assert_eq!(costs(), Default::default());
        turn(false);
        show([3, 3]);
        assert_eq!(costs(), Default::default(), "no script, no record");
    }
}
