//! The bright line around what the pointer is on, made from the polygons the
//! frame draws anyway: the pose of a figure is the one in the picture.
use super::*;
pub(crate) use render::outline::OutlineKind;
use render::outline::{OutlineFrame, OutlineLook};
use std::sync::atomic::{AtomicBool, Ordering};

/// One object with a line around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Outlined {
    pub on: Around,
    pub kind: OutlineKind,
    /// 0 to 1: how far it has come in.
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Around {
    /// A thing of the world by its index, with what it wears and holds.
    Thing(usize),
    /// A place on the floor without a model of its own.
    Floor { at: [f32; 3], radius: f32 },
}

/// What the running game wants outlined in this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Outlines {
    pub all: Vec<Outlined>,
    /// Real pixels of the output.
    pub width: f32,
    /// `0xAARRGGBB` in the order of [`OutlineKind`].
    pub colors: [u32; 4],
    /// The line stands for the older tint of the cursor's target.
    pub instead: bool,
}

/// The graphics card has refused the line once: the older tint stays.
static REFUSED: AtomicBool = AtomicBool::new(false);

pub(crate) fn refused() -> bool {
    REFUSED.load(Ordering::Relaxed)
}

/// The corners of a flat round place, a little above the floor.
fn ring(at: [f32; 3], radius: f32) -> impl Iterator<Item = [f64; 3]> {
    const SIDES: u32 = 24;
    (0..SIDES).map(move |i| {
        let (s, c) = (f64::from(i) / f64::from(SIDES) * std::f64::consts::TAU).sin_cos();
        let r = f64::from(radius);
        [
            f64::from(at[0]) + r * c,
            f64::from(at[1]) + r * s,
            f64::from(at[2]) + 1.,
        ]
    })
}

/// `view` in pixels of the output, without the scaler's sub-pixel shift.
fn lines(frame: &SceneFrame, view: &WorldView, arena: &FrameArena) -> OutlineFrame {
    let o = &frame.outlines;
    let look = OutlineLook {
        width: o.width,
        colors: o.colors,
    };
    let mut out = OutlineFrame::new(view, look);
    for one in &o.all {
        match one.on {
            Around::Floor { at, radius } => {
                out.object(one.kind, one.strength, [ring(at, radius)]);
            }
            Around::Thing(ti) => {
                let polygons = frame
                    .draws
                    .iter()
                    .filter(|d| {
                        d.class == Class::Model && d.thing == Some(ti) && d.material.is_some()
                    })
                    .flat_map(|d| arena.polygons(d.polygons))
                    .map(|p| p.iter().map(|v| v.pos));
                out.object(one.kind, one.strength, polygons);
            }
        }
    }
    out
}

/// After the world is finished in the output and before anything of the
/// interface. Without an object nothing happens at all.
pub(super) fn draw(
    dev: &mut dyn RenderDevice,
    frame: &SceneFrame,
    view: &WorldView,
    arena: &FrameArena,
) {
    if frame.outlines.all.is_empty() || refused() {
        return;
    }
    let lines = lines(frame, view, arena);
    if !lines.is_empty() && !dev.draw_outlines(&lines) {
        REFUSED.store(true, Ordering::Relaxed);
    }
}
