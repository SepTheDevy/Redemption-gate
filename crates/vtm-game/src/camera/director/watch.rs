//! Looks at the running picture. People go their own ways, and a view that was good when it was chosen may show the
//! back of someone who has stopped in front of the lens.
use super::super::pose::{Vec3, length, sub};
use super::super::{CameraWorld, ThingId};
use super::film::Frame;
use super::set::{head, veil, way_to};

/// Bystanders take no more of a picture than this.
const CROWD: f32 = 0.42;

/// Where the head of `who` is, when it is in the picture with no wall in front of it.
pub(in crate::camera) fn seen(
    world: &dyn CameraWorld,
    frame: &Frame,
    aspect: f32,
    who: ThingId,
) -> Option<Vec3> {
    let face = head(world, who)?;
    let at = frame.project(face, aspect)?;
    if at[0].abs() > 1. || at[1].abs() > 1.04 {
        return None;
    }
    let open =
        way_to(world, face, frame.eye, 1.).is_none_or(|end| length(sub(frame.eye, end)) < 12.);
    open.then_some(face)
}

/// Whether the face of `who` is in the picture, with nobody and no wall in front of it.
pub(in crate::camera) fn shows(
    world: &dyn CameraWorld,
    frame: &Frame,
    aspect: f32,
    who: ThingId,
    crowd: &[ThingId],
) -> bool {
    let Some(face) = seen(world, frame, aspect, who) else {
        return false;
    };
    let (Some(at), Some(size)) = (frame.project(face, aspect), frame.unit(face)) else {
        return false;
    };
    let covers = |front: Vec3| {
        let (Some(seen), Some(v)) = (frame.unit(front), veil(frame, aspect, front, face)) else {
            return false;
        };
        // Someone behind the face, or much lower, hides nothing.
        let low = frame
            .project(front, aspect)
            .is_none_or(|f| f[1] + 19. * seen < at[1] - 8. * size);
        seen > size * 1.06 && (!low && v.free < -12. * size / aspect || v.taken > CROWD)
    };
    !(crowd.iter().filter(|&&id| id != who))
        .filter_map(|&id| head(world, id))
        .any(covers)
}
