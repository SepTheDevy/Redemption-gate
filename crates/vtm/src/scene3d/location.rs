//! The location arena (performance phase 2b "Static world", `rules` §4; engine internals, no original
//! behaviour): the level's polygons do not change while a location runs, so the world groups and sky windows of every
//! sector are built once, when the location's first frame is built, into the front of the frame arena, and each frame
//! refers to them instead of building them again.
//!
//! * [`LocationWorld`]: the location the arena's front part was built for, the arena mark where that part ends, and
//!   one [`StaticGroup`] per group and sector (in level-file order). The frame arena keeps the part before the mark
//!   from frame to frame (the next build truncates to it instead of clearing, [`super::build_frame`]); the location
//!   world travels with the arena in the [`super::SceneFrame`], so the two always belong together (a frame built
//!   without a previous one builds both again).
//! * [`StaticGroup`]: a group's polygons as the per-frame build made them (each surface with at least three corners,
//!   vertices as before: position, colour and the two coordinate sets), their surface indices and, per polygon, the
//!   plane of the back-face test or none. What depends on the frame is left to the frame:
//!   which polygons face the camera ([`LocationWorld::facing_into`]: the same test, the same expression), the sector's
//!   rectangle of the walk, and in the scene pass the light-style levels, slide offsets, splats and narrowing.
//! * A frame's world group takes the static list itself when every polygon faces the camera, the facing run of it when
//!   those are contiguous, and otherwise a copy of just the facing polygons after the location part (the per-frame
//!   part of the arena). The values, the order of the polygons and of the groups are those of the per-frame build, so
//!   the device input is unchanged (R4).
//!
//! The location part of the arena is the same layout as the frame arena (flat vertices plus polygon ends, one list
//! per group and sector), so the fast path of phase G can upload it once per location
//! ([`LocationWorld::flat`]).

use render::world3d::arena::{ArenaMark, FrameArena, Polys};
use render::world3d::scene::WorldVertex;
use vtm_formats::world::nil;

use super::reuse::{MatName, mat_name};
use super::{
    GROUP_NO_BACKFACE, GROUP_NOT_NORMAL, GROUP_REFLECTIVE, GROUP_SKY_WINDOW, LightmapRef, dot, f64v,
};

/// What the frame does with a world group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupKind {
    /// A world draw of the facing polygons.
    #[default]
    World,
    /// A sky window (group flag 0x200, §11): each polygon is a window of its sector, measured, never drawn.
    Window,
    /// Not drawn in the world pass (group flags 0x8000 reflective or 0x8 never in the normal pass); no polygons kept.
    Hidden,
}

/// One group of a sector in the location arena.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaticGroup {
    pub kind: GroupKind,
    /// The group's polygons with at least three corners, in surface order (empty for [`GroupKind::Hidden`]).
    pub polygons: Polys,
    /// The surface index (in its sector) of each polygon.
    pub surfaces: Vec<usize>,
    /// The back-face plane (normal, d) of each polygon: the polygon is left out of a frame whose eye has
    /// `normal · eye <= d`; `None`: always drawn (no back-face test for the group, or no such plane).
    pub facing: Vec<Option<([f64; 3], f64)>>,
    /// Whether a polygon has a back-face plane (otherwise the whole list is drawn in every frame).
    pub tested: bool,
    pub material: Option<MatName>,
    pub lightmaps: Vec<LightmapRef>,
    pub flags: u32,
}

/// The static world of the location in the front of the frame arena (see the module).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocationWorld {
    /// The location the part was built for ([`super::SceneFrame::location`]); `None`: nothing built.
    pub location: Option<u64>,
    /// The arena as the location part left it: each frame's own lists come after it.
    pub mark: ArenaMark,
    /// The groups of each sector, in level-file order.
    pub sectors: Vec<Vec<StaticGroup>>,
}

impl LocationWorld {
    /// Whether the part was built for `location` of `level` (the sector count guards a mismatch).
    pub fn holds(&self, location: u64, level: &nil::Level) -> bool {
        self.location == Some(location) && self.sectors.len() == level.sectors.len()
    }

    /// Builds the location part of `level` for `location` at the start of `arena` (cleared first).
    pub fn build(&mut self, level: &nil::Level, location: u64, arena: &mut FrameArena) {
        arena.clear();
        self.sectors.clear();
        for sec in &level.sectors {
            let mut groups = Vec::with_capacity(sec.groups.len());
            let mut surface = 0usize;
            let mut sv = 0usize;
            for g in &sec.groups {
                let window = g.flags & GROUP_SKY_WINDOW != 0;
                let kind = if window {
                    GroupKind::Window
                } else if g.flags & (GROUP_REFLECTIVE | GROUP_NOT_NORMAL) != 0 {
                    GroupKind::Hidden
                } else {
                    GroupKind::World
                };
                let mark = arena.mark();
                let mut surfaces = Vec::new();
                let mut facing = Vec::new();
                // The surfaces of the group follow each other; their corners are runs of the sector's surface
                // vertices (as the per-frame build walked them: a missing surface ends the group's run, a run past the
                // end is skipped).
                for _ in 0..g.surface_count {
                    let Some(sf) = sec.surfaces.get(surface) else {
                        break;
                    };
                    let this = surface;
                    surface += 1;
                    let n = usize::from(sf.vertex_count);
                    let verts = sec.surface_vertices.get(sv..sv + n);
                    sv += n;
                    let Some(verts) = verts else { continue };
                    if kind == GroupKind::Hidden {
                        continue;
                    }
                    for v in verts {
                        if let Some(p) = sec.vertices.get(usize::from(v.vertex)) {
                            arena.push(WorldVertex {
                                pos: f64v(*p),
                                diffuse: v.colour,
                                uv: [v.uv, v.lightmap_uv],
                            });
                        }
                    }
                    if arena.open_len() >= 3 {
                        arena.close();
                        surfaces.push(this);
                        // §5.2: polygons whose plane does not face the camera are left out, unless the group has no
                        // back-face test (sky windows are measured whole, §11).
                        facing.push(
                            sec.planes
                                .get(usize::from(sf.plane))
                                .filter(|_| !window && g.flags & GROUP_NO_BACKFACE == 0)
                                .map(|pl| (f64v(pl.normal), f64::from(pl.d))),
                        );
                    } else {
                        arena.discard_open();
                    }
                }
                let material = usize::try_from(g.material)
                    .ok()
                    .and_then(|m| level.materials.get(m))
                    .map(|m| mat_name(m));
                groups.push(StaticGroup {
                    kind,
                    polygons: arena.since(mark),
                    tested: facing.iter().any(Option::is_some),
                    surfaces,
                    facing,
                    material,
                    lightmaps: g
                        .lightmaps
                        .iter()
                        .filter_map(|r| {
                            Some(LightmapRef {
                                index: u32::try_from(r.index).ok()?,
                                style: r.reserved,
                            })
                        })
                        .collect(),
                    flags: g.flags,
                });
            }
            self.sectors.push(groups);
        }
        self.location = Some(location);
        self.mark = arena.mark();
        // The fast path's level geometry: uploaded once per static part.
        arena.set_static();
    }

    /// The indices (in the group's list) of the polygons of `g` that face the eye `eye`, into `out`.
    pub fn facing_into(g: &StaticGroup, eye: [f64; 3], out: &mut Vec<usize>) {
        out.clear();
        if !g.tested {
            out.extend(0..g.polygons.len());
            return;
        }
        out.extend(
            g.facing
                .iter()
                .enumerate()
                .filter(|(_, f)| !f.is_some_and(|(n, d)| dot(n, eye) <= d))
                .map(|(i, _)| i),
        );
    }

    /// The list of a frame's world group: the polygons `kept` of `g` (ascending): the static list itself, its facing
    /// run, or a copy of the facing polygons appended to `arena`.
    pub fn drawn(g: &StaticGroup, kept: &[usize], arena: &mut FrameArena) -> Polys {
        match (kept.first(), kept.last()) {
            _ if kept.len() == g.polygons.len() => g.polygons,
            (Some(&a), Some(&b)) if b - a + 1 == kept.len() => g.polygons.slice(a..b + 1),
            (None, _) | (_, None) => Polys::EMPTY,
            _ => {
                let mut next = kept.iter().copied().peekable();
                arena.copy_select(g.polygons, |i| {
                    let take = next.peek() == Some(&i);
                    if take {
                        next.next();
                    }
                    take
                })
            }
        }
    }

    /// The location part as phase G would upload it: the arena's vertices and the number of them that belong to the
    /// location (the frame's own lists follow).
    pub fn flat<'a>(&self, arena: &'a FrameArena) -> &'a [WorldVertex] {
        &arena.all_vertices()[..self.vertex_count()]
    }

    /// The number of vertices of the location part.
    pub fn vertex_count(&self) -> usize {
        self.mark.vertex_count()
    }
}
