//! The frame arena of the scene's polygon lists (performance phase 1b, `rules` §4; engine internals, no
//! original behaviour): every world polygon of a frame lives in one flat list of vertices plus the polygon ends, and a
//! draw's polygon list is a range of polygons in it ([`Polys`]). The arena is cleared, not freed, from frame to frame,
//! so once its lists have grown to a frame's size building and drawing the scene allocates nothing for its polygons.
//!
//! API:
//!
//! * Building: [`FrameArena::push`] appends a vertex to the open polygon and [`FrameArena::close`] ends it (an open
//!   polygon can be dropped again with [`FrameArena::discard_open`]); [`FrameArena::push_polygon`] does both. A list is
//!   the polygons made between a [`FrameArena::mark`] and [`FrameArena::since`] that mark. [`FrameArena::truncate`]
//!   drops everything made after a mark (a scratch list, or the drawing's own lists before the next drawing of the same
//!   frame); [`FrameArena::clear`] empties the arena for the next frame and keeps its capacity.
//! * Reading: [`FrameArena::polygons`] (each polygon as a vertex slice, in order), [`FrameArena::polygon`] /
//!   [`FrameArena::get`] (one polygon of a list), [`FrameArena::vertices`] (a list's vertices as one slice: the
//!   polygons of a list are contiguous) and [`FrameArena::all_vertices`] (the whole flat vertex array).
//! * Changed copies: [`FrameArena::copy`], [`FrameArena::copy_map`] (every vertex through a function),
//!   [`FrameArena::copy_polygon_map`] (one polygon) and [`FrameArena::copy_select`] (the chosen polygons, in order)
//!   append a new list; [`FrameArena::vertices_mut`] changes a list in place (only before it is shared).
//!
//! A [`Polys`] is plain data (two polygon indices): draws copy it freely, and two draws may share one list. The later
//! batches build on this: the passes refer to ranges instead of copying lists (m10-alloc-passes), the motion history
//! keeps the previous frame's moving draws in arenas of its own, two swapped at the frame's end, and finds a draw's
//! previous vertices by object and draw ordinal ([`FrameArena::copy_from`]; m10-motion, Q1650), the static level geometry is built once per location before a mark that
//! every frame truncates to instead of clearing (m10-world: the location part, the vertices before the mark's
//! [`ArenaMark::vertex_count`]), and the fast path uploads [`FrameArena::all_vertices`] as one flat vertex array (phase
//! G).
//!
//! The fast path: [`FrameArena::set_static`] marks the arena's front part
//! (the location part) as the level geometry, with a process-unique id, uploaded once per id. While origins are tracked
//! ([`FrameArena::set_origin_tracking`]; only the fast path turns it on) each polygon after the static part records the
//! static polygon it is a copy of and the change of its coordinate set 0 ([`Uv0`]): [`FrameArena::copy`] and
//! [`FrameArena::copy_select`] keep it, [`FrameArena::copy_shifted`] and [`FrameArena::copy_scaled`] compose it, and
//! every other new polygon has none ([`FrameArena::origin`]). Untracked (the exact path) nothing is recorded.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use super::scene::WorldVertex;

/// A list of polygons in a [`FrameArena`]: the polygons `first .. end` of the arena.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Polys {
    first: u32,
    end: u32,
}

impl Polys {
    /// The empty list.
    pub const EMPTY: Polys = Polys { first: 0, end: 0 };

    /// The number of polygons.
    pub fn len(self) -> usize {
        (self.end - self.first) as usize
    }

    pub fn is_empty(self) -> bool {
        self.end == self.first
    }

    /// The arena's polygon indices of the list.
    pub fn indices(self) -> Range<usize> {
        self.first as usize..self.end as usize
    }

    /// The polygons `r` of the list (indices within the list) as a list of their own.
    pub fn slice(self, r: Range<usize>) -> Polys {
        assert!(r.start <= r.end && r.end <= self.len(), "polygon range");
        Polys {
            first: self.first + r.start as u32,
            end: self.first + r.end as u32,
        }
    }
}

/// A point in the making of an arena (its vertex and polygon counts, no polygon open).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArenaMark {
    verts: u32,
    polys: u32,
}

impl ArenaMark {
    /// The number of vertices before the mark.
    pub fn vertex_count(self) -> usize {
        self.verts as usize
    }

    /// The number of polygons before the mark.
    pub fn polygon_count(self) -> usize {
        self.polys as usize
    }
}

/// The change of a polygon's coordinate set 0 against its static source: `u · scale + offset` (component-wise).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Uv0 {
    pub scale: f32,
    pub offset: [f32; 2],
}

impl Uv0 {
    /// No change.
    pub const SAME: Uv0 = Uv0 {
        scale: 1.0,
        offset: [0.0, 0.0],
    };

    /// This change followed by adding `off`.
    pub fn shifted(self, off: [f32; 2]) -> Uv0 {
        Uv0 {
            scale: self.scale,
            offset: [self.offset[0] + off[0], self.offset[1] + off[1]],
        }
    }

    /// This change followed by multiplying by `s`.
    pub fn scaled(self, s: f32) -> Uv0 {
        Uv0 {
            scale: self.scale * s,
            offset: self.offset.map(|o| o * s),
        }
    }
}

/// A polygon's origin: its static polygon (`u32::MAX`: none) and its coordinate-set-0 change.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Origin {
    poly: u32,
    uv0: Uv0,
}

impl Origin {
    const NONE: Origin = Origin {
        poly: u32::MAX,
        uv0: Uv0::SAME,
    };
}

/// The ids of static parts (process-unique, never reused; 0 is none).
static STATIC_IDS: AtomicU64 = AtomicU64::new(1);

/// The polygons of a frame (see the module): the vertices of all polygons one after another, and the end of each
/// polygon in that list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameArena {
    verts: Vec<WorldVertex>,
    ends: Vec<u32>,
    /// The static part (the fast path's level geometry): where it ends and its id (0: none).
    static_mark: ArenaMark,
    static_id: u64,
    /// Whether origins are tracked; then `origins` has one entry per polygon (the static ones their own).
    tracking: bool,
    origins: Vec<Origin>,
}

impl FrameArena {
    pub fn new() -> FrameArena {
        FrameArena::default()
    }

    /// Empties the arena for the next frame; the capacity stays (and the origin tracking, but no static part).
    pub fn clear(&mut self) {
        self.verts.clear();
        self.ends.clear();
        self.origins.clear();
        self.static_mark = ArenaMark::default();
        self.static_id = 0;
    }

    /// Marks everything in the arena as its static part (the location part, m10-world) with a new id.
    pub fn set_static(&mut self) {
        self.static_mark = self.mark();
        self.static_id = STATIC_IDS.fetch_add(1, Ordering::Relaxed);
        if self.tracking {
            self.origins.clear();
            self.origins
                .extend((0..self.ends.len() as u32).map(|poly| Origin {
                    poly,
                    uv0: Uv0::SAME,
                }));
        }
    }

    /// The static part: its id and where it ends; `None` when there is none.
    pub fn static_part(&self) -> Option<(u64, ArenaMark)> {
        (self.static_id != 0).then_some((self.static_id, self.static_mark))
    }

    /// Turns the recording of origins on or off (the fast path; see the module). Turned on, the polygons there are get
    /// their origins (the static part its own, every other none).
    pub fn set_origin_tracking(&mut self, on: bool) {
        if on == self.tracking {
            return;
        }
        self.tracking = on;
        self.origins.clear();
        if on {
            let n = self.static_mark.polys;
            self.origins.extend((0..self.ends.len() as u32).map(|poly| {
                if poly < n {
                    Origin {
                        poly,
                        uv0: Uv0::SAME,
                    }
                } else {
                    Origin::NONE
                }
            }));
        }
    }

    /// The static polygon (a polygon number of the arena, before the static part's end) polygon `i` of `polys` is a
    /// copy of and the change of its coordinate set 0; `None` when it has none or origins are not tracked.
    pub fn origin(&self, polys: Polys, i: usize) -> Option<(u32, Uv0)> {
        let k = polys.first as usize + i;
        if k >= polys.end as usize {
            return None;
        }
        if k < self.static_mark.polys as usize && self.static_id != 0 {
            return Some((k as u32, Uv0::SAME));
        }
        let o = self.origins.get(k)?;
        (o.poly != u32::MAX).then_some((o.poly, o.uv0))
    }

    /// The recorded origin of arena polygon `k` (none untracked).
    fn origin_at(&self, k: usize) -> Origin {
        self.origins.get(k).copied().unwrap_or(Origin::NONE)
    }

    /// Sets the origin of the polygon closed last (tracked only).
    fn set_last_origin(&mut self, o: Origin) {
        if self.tracking
            && let Some(last) = self.origins.last_mut()
        {
            *last = o;
        }
    }

    /// The arena as it stands (no polygon may be open).
    pub fn mark(&self) -> ArenaMark {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        ArenaMark {
            verts: self.verts.len() as u32,
            polys: self.ends.len() as u32,
        }
    }

    /// Drops every polygon made after `mark` (and an open one); the lists made before it stay valid (a static part
    /// that reached past the mark is none any more).
    pub fn truncate(&mut self, mark: ArenaMark) {
        self.verts.truncate(mark.verts as usize);
        self.ends.truncate(mark.polys as usize);
        self.origins.truncate(mark.polys as usize);
        if self.static_mark.polys > mark.polys {
            self.static_mark = ArenaMark::default();
            self.static_id = 0;
        }
    }

    /// The polygons made since `mark`, as one list.
    pub fn since(&self, mark: ArenaMark) -> Polys {
        Polys {
            first: mark.polys,
            end: self.ends.len() as u32,
        }
    }

    /// The number of polygons in the arena.
    pub fn polygon_count(&self) -> usize {
        self.ends.len()
    }

    /// Appends a vertex to the open polygon (a new one when none is open).
    pub fn push(&mut self, v: WorldVertex) {
        self.verts.push(v);
    }

    /// The number of vertices of the open polygon (0 when none is open).
    pub fn open_len(&self) -> usize {
        self.verts.len() - self.ends.last().map_or(0, |&e| e as usize)
    }

    /// Ends the open polygon (an empty polygon when none is open).
    pub fn close(&mut self) {
        self.ends.push(self.verts.len() as u32);
        if self.tracking {
            self.origins.push(Origin::NONE);
        }
    }

    /// Drops the vertices of the open polygon.
    pub fn discard_open(&mut self) {
        let start = self.ends.last().map_or(0, |&e| e as usize);
        self.verts.truncate(start);
    }

    /// Appends one polygon.
    pub fn push_polygon(&mut self, vertices: impl IntoIterator<Item = WorldVertex>) {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        self.verts.extend(vertices);
        self.close();
    }

    /// Appends the polygons and returns them as a list.
    pub fn push_polygons(&mut self, polygons: &[Vec<WorldVertex>]) -> Polys {
        let m = self.mark();
        for p in polygons {
            self.push_polygon(p.iter().copied());
        }
        self.since(m)
    }

    fn start(&self, k: usize) -> usize {
        if k == 0 { 0 } else { self.ends[k - 1] as usize }
    }

    /// The vertex indices of polygon `k` of the arena.
    fn span(&self, k: usize) -> Range<usize> {
        self.start(k)..self.ends[k] as usize
    }

    /// Polygon `i` of `polys`; panics when there is none.
    pub fn polygon(&self, polys: Polys, i: usize) -> &[WorldVertex] {
        assert!(i < polys.len(), "polygon index");
        &self.verts[self.span(polys.first as usize + i)]
    }

    /// Polygon `i` of `polys`, `None` when there is none.
    pub fn get(&self, polys: Polys, i: usize) -> Option<&[WorldVertex]> {
        (i < polys.len()).then(|| self.polygon(polys, i))
    }

    /// The polygons of `polys` in order, each as its vertices.
    pub fn polygons(&self, polys: Polys) -> PolyIter<'_> {
        PolyIter {
            arena: self,
            range: polys.indices(),
        }
    }

    /// The vertex indices of `polys` in [`FrameArena::all_vertices`].
    pub fn vertex_range(&self, polys: Polys) -> Range<usize> {
        if polys.is_empty() {
            return 0..0;
        }
        self.start(polys.first as usize)..self.ends[polys.end as usize - 1] as usize
    }

    /// The vertices of `polys`, polygon after polygon.
    pub fn vertices(&self, polys: Polys) -> &[WorldVertex] {
        &self.verts[self.vertex_range(polys)]
    }

    /// The vertices of `polys` to change in place (only a list no draw shares yet).
    pub fn vertices_mut(&mut self, polys: Polys) -> &mut [WorldVertex] {
        let r = self.vertex_range(polys);
        &mut self.verts[r]
    }

    /// Every vertex of the arena (the flat vertex array).
    pub fn all_vertices(&self) -> &[WorldVertex] {
        &self.verts
    }

    /// The end of every polygon of the arena in [`FrameArena::all_vertices`] (ascending).
    pub fn polygon_ends(&self) -> &[u32] {
        &self.ends
    }

    /// Whether the list `polys` of this arena and the list `other` of `from` have the same polygon shapes: as many
    /// polygons, each with as many vertices as its counterpart.
    pub fn same_shapes(&self, polys: Polys, from: &FrameArena, other: Polys) -> bool {
        if polys.len() != other.len() {
            return false;
        }
        let (ra, rb) = (self.vertex_range(polys), from.vertex_range(other));
        if ra.len() != rb.len() {
            return false;
        }
        // Each polygon's end relative to its list's first vertex.
        let (sa, sb) = (ra.start as u32, rb.start as u32);
        self.ends[polys.indices()]
            .iter()
            .zip(&from.ends[other.indices()])
            .all(|(&x, &y)| x - sa == y - sb)
    }

    /// Whether the list `polys` of this arena and the list `other` of `from` have the same polygon shapes (the vertex
    /// count of each polygon) and the same texture coordinates, compared bit for bit; positions and colours do not
    /// count. The same answer as comparing them polygon by polygon and vertex by vertex, over the flat vertex ranges.
    pub fn same_shapes_and_uv(&self, polys: Polys, from: &FrameArena, other: Polys) -> bool {
        if !self.same_shapes(polys, from, other) {
            return false;
        }
        let (ra, rb) = (self.vertex_range(polys), from.vertex_range(other));
        let bits = |v: &WorldVertex| {
            [
                v.uv[0][0].to_bits(),
                v.uv[0][1].to_bits(),
                v.uv[1][0].to_bits(),
                v.uv[1][1].to_bits(),
            ]
        };
        self.verts[ra]
            .iter()
            .zip(&from.verts[rb])
            .all(|(v, w)| bits(v) == bits(w))
    }

    /// Appends a copy of `polys`.
    pub fn copy(&mut self, polys: Polys) -> Polys {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        let m = self.mark();
        let r = self.vertex_range(polys);
        let shift = self.verts.len() as u32 - r.start as u32;
        self.verts.extend_from_within(r);
        for k in polys.indices() {
            let e = self.ends[k] + shift;
            self.ends.push(e);
        }
        if self.tracking {
            for k in polys.indices() {
                let o = self.origin_at(k);
                self.origins.push(o);
            }
        }
        self.since(m)
    }

    /// Appends a copy of the list `polys` of another arena `from` (the motion history's own arenas, m10-motion).
    pub fn copy_from(&mut self, from: &FrameArena, polys: Polys) -> Polys {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        let m = self.mark();
        let r = from.vertex_range(polys);
        let base = self.verts.len() as u32;
        let start = r.start as u32;
        self.verts.extend_from_slice(&from.verts[r]);
        for k in polys.indices() {
            self.ends.push(from.ends[k] - start + base);
            if self.tracking {
                self.origins.push(Origin::NONE);
            }
        }
        self.since(m)
    }

    /// Appends a copy of `polys` with every vertex `v` replaced by `f(v)`, in order.
    pub fn copy_map(
        &mut self,
        polys: Polys,
        mut f: impl FnMut(&WorldVertex) -> WorldVertex,
    ) -> Polys {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        let m = self.mark();
        for k in polys.indices() {
            for i in self.span(k) {
                let v = f(&self.verts[i]);
                self.verts.push(v);
            }
            self.close();
        }
        self.since(m)
    }

    /// Appends polygon `i` of `polys` with every vertex `v` replaced by `f(v)`, as a list of one polygon.
    pub fn copy_polygon_map(
        &mut self,
        polys: Polys,
        i: usize,
        f: impl FnMut(&WorldVertex) -> WorldVertex,
    ) -> Polys {
        self.copy_map(polys.slice(i..i + 1), f)
    }

    /// Appends a copy of the polygons of `polys` whose index in the list passes `keep`, in order.
    pub fn copy_select(&mut self, polys: Polys, mut keep: impl FnMut(usize) -> bool) -> Polys {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        let m = self.mark();
        for (i, k) in polys.indices().enumerate() {
            if keep(i) {
                let r = self.span(k);
                self.verts.extend_from_within(r);
                self.close();
                let o = self.origin_at(k);
                self.set_last_origin(o);
            }
        }
        self.since(m)
    }

    /// Appends a copy of `polys` with `off` added to coordinate set 0 of every vertex (`u + off` per component; the
    /// slide offset of `scene3d.rs` `shifted`, the same expression), its origins composed.
    pub fn copy_shifted(&mut self, polys: Polys, off: [f32; 2]) -> Polys {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        let m = self.mark();
        for k in polys.indices() {
            for i in self.span(k) {
                let v = self.verts[i];
                self.verts.push(WorldVertex {
                    uv: [[v.uv[0][0] + off[0], v.uv[0][1] + off[1]], v.uv[1]],
                    ..v
                });
            }
            self.close();
            let o = self.origin_at(k);
            self.set_last_origin(Origin {
                uv0: o.uv0.shifted(off),
                ..o
            });
        }
        self.since(m)
    }

    /// Appends a copy of `polys` with coordinate set 0 of every vertex multiplied by `s` (`c · s` per component; the
    /// detail pass of `scene3d.rs` `scaled`, the same expression), its origins composed.
    pub fn copy_scaled(&mut self, polys: Polys, s: f32) -> Polys {
        debug_assert_eq!(self.open_len(), 0, "a polygon is open");
        let m = self.mark();
        for k in polys.indices() {
            for i in self.span(k) {
                let v = self.verts[i];
                self.verts.push(WorldVertex {
                    uv: [v.uv[0].map(|c| c * s), v.uv[1]],
                    ..v
                });
            }
            self.close();
            let o = self.origin_at(k);
            self.set_last_origin(Origin {
                uv0: o.uv0.scaled(s),
                ..o
            });
        }
        self.since(m)
    }
}

/// The polygons of a list in order ([`FrameArena::polygons`]).
#[derive(Clone, Debug)]
pub struct PolyIter<'a> {
    arena: &'a FrameArena,
    range: Range<usize>,
}

impl<'a> Iterator for PolyIter<'a> {
    type Item = &'a [WorldVertex];

    fn next(&mut self) -> Option<&'a [WorldVertex]> {
        let k = self.range.next()?;
        Some(&self.arena.verts[self.arena.span(k)])
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.range.size_hint()
    }
}

impl ExactSizeIterator for PolyIter<'_> {}

impl<'a> DoubleEndedIterator for PolyIter<'a> {
    fn next_back(&mut self) -> Option<&'a [WorldVertex]> {
        let k = self.range.next_back()?;
        Some(&self.arena.verts[self.arena.span(k)])
    }
}
