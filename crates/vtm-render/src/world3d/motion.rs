//! The previous frame of the world view for the motion vectors of DLSS (engine extension, `dlss` §5): the
//! previous frame's projection (camera rectangle, lens, camera) and the previous world positions of the vertices of
//! the draws that move.
//!
//! "For every scene vertex the engine supplies its screen position in the previous frame (the same object and vertex,
//! with that frame's camera, model transform and skeletal pose)": the scene pass ([`super::scene::render_world_view_motion`])
//! projects each vertex's previous world position with the previous camera. Static classes (world groups, their
//! splats and marks, the transparent world groups) have not moved: their previous position is their position now.
//! Every other draw (models and their passes, shadows, the sky, particles and queued effects) is matched with the
//! previous frame's draw of the same object: the same [`SceneDraw::object`], class, mode, textures, polygon shapes and
//! texture coordinates, taken in draw order when several are alike (Q902 (m8-dlss)); its vertices' world positions then
//! are the previous positions. A draw without such a match (its first frame, a particle system whose count changed, an
//! animated texture coordinate) uses its positions now: only the camera's motion.
//!
//! Bookkeeping (performance phase 4, `rules` §4): the history keeps two arenas of its
//! own ([`FrameArena`]), the previous frame's moving draws and this frame's, swapped when the frame ends; a moving
//! draw's polygons are appended to this frame's arena as one flat copy (no list per polygon, nothing freed from frame
//! to frame). A draw is found by its object and its ordinal: the draws of a frame that agree in object, class, mode,
//! textures and polygon and vertex counts share a bucket (one hash of those few fields per draw); in the bucket the
//! draws whose polygon shapes and texture coordinates are equal (compared bit for bit) are numbered in draw order,
//! and a draw takes the previous frame's draw of its bucket with the same contents and the same number. This is the
//! match described above, exactly (Q1650 (m10-motion)).

use std::collections::HashMap;

use super::arena::{FrameArena, Polys};
use super::census::Class;
use super::scene::{PrevView, SceneDraw, WorldView};
use crate::device::TextureId;

/// The previous frame of a world view (see the module).
#[derive(Clone, Debug, Default)]
pub struct MotionHistory {
    view: Option<PrevView>,
    /// The previous frame's moving draws.
    prev: MovingDraws,
    /// This frame's, as the draws are taken.
    next: MovingDraws,
}

/// The moving draws of one frame: their polygons (copies of the frame's), in draw order, and how to find them.
#[derive(Clone, Debug, Default)]
struct MovingDraws {
    arena: FrameArena,
    draws: Vec<Moving>,
    /// The latest draw of each bucket (an index of `draws`); the earlier ones are chained through [`Moving::older`].
    latest: BucketMap,
}

/// What a draw is bucketed by (see the module): the fields of the match that are cheap to hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Bucket {
    object: Option<u64>,
    class: u8,
    mode: &'static str,
    textures: [Option<TextureId>; 2],
    polygons: u32,
    vertices: u32,
}

/// A moving draw of a frame.
#[derive(Clone, Copy, Debug)]
struct Moving {
    /// Its polygons in [`MovingDraws::arena`].
    polys: Polys,
    /// Its number among the earlier draws of its bucket with the same contents (0 for the first).
    ordinal: u32,
    /// The draw of the same bucket before it, [`NONE`] for the first.
    older: u32,
}

const NONE: u32 = u32::MAX;

/// Whether the draws of a class stand still in the world (their previous positions are their positions now).
pub fn is_static(class: Class) -> bool {
    matches!(class, Class::World | Class::Fan | Class::Transparent)
}

/// Whether two polygon lists have the same polygon shapes and texture coordinates (bit for bit); their positions and
/// colours do not count.
fn same_contents(a: &FrameArena, pa: Polys, b: &FrameArena, pb: Polys) -> bool {
    a.same_shapes_and_uv(pa, b, pb)
}

/// The hasher of the bucket table: a multiplicative hash of the bucket's few fields with a final mix (performance
/// phase 5f / T1: the table is looked up twice per moving draw; std's default hasher is keyed and slower). The table's
/// contents and every match are the same with any hasher; only the time of a lookup changes.
#[derive(Clone, Copy, Debug, Default)]
struct BucketHasher(u64);

const BUCKET_MUL: u64 = 0x9e37_79b9_7f4a_7c15;

impl std::hash::Hasher for BucketHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut w = [0u8; 8];
            w[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(w));
        }
    }

    fn write_u8(&mut self, i: u8) {
        self.write_u64(u64::from(i));
    }

    fn write_u32(&mut self, i: u32) {
        self.write_u64(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(BUCKET_MUL);
    }

    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }

    fn finish(&self) -> u64 {
        let h = self.0 ^ (self.0 >> 29);
        h.wrapping_mul(BUCKET_MUL) ^ (h >> 32)
    }
}

type BucketMap = HashMap<Bucket, u32, std::hash::BuildHasherDefault<BucketHasher>>;

impl MovingDraws {
    /// Forgets the draws; the capacity stays.
    fn clear(&mut self) {
        self.arena.clear();
        self.draws.clear();
        self.latest.clear();
    }

    /// The draw of `bucket` with the contents of `polys` (a list of `arena`) and number `ordinal`.
    fn find(
        &self,
        bucket: &Bucket,
        arena: &FrameArena,
        polys: Polys,
        ordinal: u32,
    ) -> Option<Polys> {
        let mut i = self.latest.get(bucket).copied().unwrap_or(NONE);
        while i != NONE {
            let m = self.draws[i as usize];
            if m.ordinal == ordinal && same_contents(&self.arena, m.polys, arena, polys) {
                return Some(m.polys);
            }
            i = m.older;
        }
        None
    }

    /// Notes a draw of `bucket` (its polygons `polys` of `arena`) as the latest of its bucket; returns its number.
    fn push(&mut self, bucket: Bucket, arena: &FrameArena, polys: Polys) -> u32 {
        // One lookup of the bucket for both reading and updating its latest draw.
        let index = self.draws.len() as u32;
        let older = match self.latest.entry(bucket) {
            std::collections::hash_map::Entry::Occupied(mut e) => {
                std::mem::replace(e.get_mut(), index)
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(index);
                NONE
            }
        };
        // The newest earlier draw with the same contents holds the highest number so far.
        let mut ordinal = 0;
        let mut i = older;
        while i != NONE {
            let m = self.draws[i as usize];
            if same_contents(&self.arena, m.polys, arena, polys) {
                ordinal = m.ordinal + 1;
                break;
            }
            i = m.older;
        }
        let copy = self.arena.copy_from(arena, polys);
        self.draws.push(Moving {
            polys: copy,
            ordinal,
            older,
        });
        ordinal
    }
}

/// The previous frame's polygons of a draw (its vertices' previous world positions are their `pos`): a list of the
/// history's previous arena, with the same polygon shapes as the draw's. Only the history makes one (after comparing
/// the shapes), so a user may rely on the shapes: vertex `k` of the list is the previous position of the draw's vertex
/// `k`.
// `#[non_exhaustive]` would not stop the rest of this crate from making one; the private field does.
#[allow(clippy::manual_non_exhaustive)]
#[derive(Clone, Copy, Debug)]
pub struct PrevPolygons<'a> {
    pub arena: &'a FrameArena,
    pub polys: Polys,
    /// Private: no one else makes one.
    _checked: (),
}

impl<'a> PrevPolygons<'a> {}

impl MotionHistory {
    pub fn new() -> MotionHistory {
        MotionHistory::default()
    }

    /// Forgets the previous frame (a location change, a load, a camera cut, a resize): the next frame has no motion.
    /// The history's buffers keep their capacity.
    pub fn reset(&mut self) {
        self.view = None;
        self.prev.clear();
        self.next.clear();
    }

    /// The previous frame's projection, `None` on the first frame after a reset.
    pub fn previous_view(&self) -> Option<&PrevView> {
        self.view.as_ref()
    }

    /// The previous world positions of a draw's vertices (the previous frame's polygons of the same object, see the
    /// module), `None` when they are its positions now (a static class, or no matching draw in the previous frame);
    /// notes the draw for the next frame. The draw's polygons are a list of `arena`.
    pub fn previous_positions(
        &mut self,
        d: &SceneDraw,
        arena: &FrameArena,
    ) -> Option<PrevPolygons<'_>> {
        if is_static(d.class) {
            return None;
        }
        let bucket = Bucket {
            object: d.object,
            class: d.class as u8,
            mode: d.mode,
            textures: d.textures,
            polygons: d.polygons.len() as u32,
            vertices: arena.vertex_range(d.polygons).len() as u32,
        };
        let ordinal = self.next.push(bucket, arena, d.polygons);
        let polys = self.prev.find(&bucket, arena, d.polygons, ordinal)?;
        Some(PrevPolygons {
            arena: &self.prev.arena,
            polys,
            _checked: (),
        })
    }

    /// Ends the frame: its projection and moving draws become the previous frame's (the two arenas are swapped, the
    /// older one emptied for the next frame).
    pub fn end_frame(&mut self, view: &WorldView) {
        self.view = Some(PrevView::of(view));
        std::mem::swap(&mut self.prev, &mut self.next);
        self.next.clear();
    }
}
