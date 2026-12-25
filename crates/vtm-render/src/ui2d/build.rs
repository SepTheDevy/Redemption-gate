//! The calls that fill a [`UiFrame`].
//!
//! Colours are straight `0xAARRGGBB` words. A tint of `0xffffffff` shows a picture as it is.

use std::f32::consts::TAU;

use super::{
    ARC, Area, BOX, Clip, Corner, DIAMOND, GLOW, PART, Point, Round, STRIP, UiFrame, UiTexture,
};

/// The corners of a rectangle in the order left top, right top, right bottom, left bottom.
const QUAD: [u32; 6] = [0, 1, 2, 0, 2, 3];
const CENTRE: [Point; 4] = [[0.; 2]; 4];
/// The limit of a shape that reads no texture or the whole of one.
const ALL: [u32; 2] = [0; 2];

/// One cross-section of a strip on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    pub left: Point,
    pub right: Point,
    /// The way travelled so far, for dashes and for the length of a texture.
    pub along: f32,
    pub colour: u32,
}

/// A dashed strip, in units of [`Bend::along`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub on: f32,
    pub off: f32,
    /// Moves the dashes forward.
    pub shift: f32,
}

/// The working memory of the calls that need more than four corners.
#[derive(Clone, Debug, Default)]
pub(super) struct Scratch {
    corners: Vec<Corner>,
    indices: Vec<u32>,
    cuts: Vec<Cut>,
}

/// A line across a strip.
#[derive(Clone, Copy, Debug)]
struct Cut {
    middle: Point,
    /// From the middle to the right, as long as one pixel of width.
    side: Point,
    half: f32,
    along: f32,
    /// How much further along the way each pixel to the right lies.
    slant: f32,
    colour: u32,
}

fn corners_of([x, y, w, h]: Area) -> [Point; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn middle([x, y, w, h]: Area) -> Point {
    [x + w * 0.5, y + h * 0.5]
}

fn grown([x, y, w, h]: Area, by: f32) -> Area {
    [x - by, y - by, w + 2. * by, h + 2. * by]
}

fn whole(r: Area) -> bool {
    // Asked for every letter: without SSE 4.1 `fract` is a call.
    r.iter().all(|&v| v as i32 as f32 == v)
}

/// Without a width or a height.
fn empty([_, _, w, h]: Area) -> bool {
    !(w > 0. && h > 0.)
}

/// From the middle of the first pixel of a part to the middle of its last.
fn inner(from: f32, size: f32) -> [f32; 2] {
    let (a, b) = (from.min(from + size), from.max(from + size));
    let inset = ((b - a) * 0.5).min(0.5);
    [(a + inset) * 8., (b - inset) * 8.]
}

/// The [`Shape::limit`](super::Shape::limit) of a part.
fn limit(texture: UiTexture, part: Area) -> [u32; 2] {
    if part == texture.whole() {
        return ALL;
    }
    let (x, y) = (inner(part[0], part[2]), inner(part[1], part[3]));
    let word = |x: f32, y: f32| u32::from(x as u16) | u32::from(y as u16) << 16;
    // 0 would stand for no limit.
    let high = [x[1], y[1]].map(|v| v.floor().max(1.));
    [word(x[0].ceil(), y[0].ceil()), word(high[0], high[1])]
}

/// The colour with its alpha times `f`.
fn thinned(argb: u32, f: f32) -> u32 {
    let a = ((argb >> 24) as f32 * f.clamp(0., 1.)).round() as u32;
    (a << 24) | (argb & 0x00ff_ffff)
}

/// A width below one pixel is drawn one pixel wide and fainter by as much.
fn hair(width: f32, argb: u32) -> (f32, u32) {
    if width < 1. {
        (1., thinned(argb, width))
    } else {
        (width, argb)
    }
}

impl UiFrame {
    #[allow(clippy::too_many_arguments)]
    fn quad(
        &mut self,
        texture: Option<(UiTexture, bool)>,
        shape: u32,
        pos: [Point; 4],
        uv: [Point; 4],
        local: [Point; 4],
        colours: [u32; 4],
    ) {
        let shape = shape | texture.map_or(0, |(t, _)| t.flags());
        let plain = colours.iter().all(|c| *c == colours[0]);
        let first = self.ink(colours[0]);
        let inks = if plain {
            [first; 4]
        } else {
            colours.map(|c| self.ink(c))
        };
        let corners = std::array::from_fn::<_, 4, _>(|i| Corner {
            pos: pos[i],
            uv: uv[i],
            local: local[i],
            colour: inks[i],
            shape,
        });
        self.mesh(texture, &corners, &QUAD);
    }

    /// A soft shape around the middle of `r`, `reach` pixels larger on every side.
    #[allow(clippy::too_many_arguments)]
    fn soft(
        &mut self,
        picture: Option<(UiTexture, Area)>,
        r: Area,
        reach: f32,
        kind: u32,
        size: [f32; 4],
        edge: f32,
        colours: [u32; 4],
    ) {
        let pos = corners_of(grown(r, reach));
        if empty(r) || self.hides(pos[0], pos[2]) {
            return;
        }
        let limit = picture.map_or(ALL, |(t, part)| limit(t, part));
        let shape = self.shape(kind, size, edge, limit);
        let m = middle(r);
        let uv = picture.map_or(CENTRE, |(_, [x, y, w, h])| {
            pos.map(|p| [x + (p[0] - r[0]) / r[2] * w, y + (p[1] - r[1]) / r[3] * h])
        });
        let local = pos.map(|p| [p[0] - m[0], p[1] - m[1]]);
        self.quad(
            picture.map(|(t, _)| (t, false)),
            shape,
            pos,
            uv,
            local,
            colours,
        );
    }

    /// A filled box or its border of the given width inside the edge (0: filled).
    fn boxed(
        &mut self,
        picture: Option<(UiTexture, Area)>,
        r: Area,
        radius: f32,
        width: f32,
        colours: [u32; 4],
    ) {
        let half = [r[2] * 0.5, r[3] * 0.5];
        let radius = radius.clamp(0., half[0].min(half[1]).max(0.));
        // On whole pixels nothing of the edge lies outside.
        let reach = if whole(r) { 0. } else { 1. };
        let size = [half[0], half[1], radius, width];
        self.soft(picture, r, reach, BOX, size, 1., colours);
    }

    /// A plain rectangle with hard edges. Give whole pixels.
    pub fn rect(&mut self, r: Area, colour: u32) {
        self.gradient(r, [colour; 4]);
    }

    /// A rectangle with a colour in each corner: left top, right top, right bottom, left bottom.
    pub fn gradient(&mut self, r: Area, colours: [u32; 4]) {
        if !empty(r) {
            self.quad(None, 0, corners_of(r), CENTRE, CENTRE, colours);
        }
    }

    /// The border of a rectangle, inside it, with hard edges.
    pub fn border(&mut self, [x, y, w, h]: Area, width: f32, colour: u32) {
        let t = width.min(w * 0.5).min(h * 0.5);
        self.rect([x, y, w, t], colour);
        self.rect([x, y + h - t, w, t], colour);
        self.rect([x, y + t, t, h - 2. * t], colour);
        self.rect([x + w - t, y + t, t, h - 2. * t], colour);
    }

    /// A whole texture.
    pub fn image(&mut self, texture: UiTexture, r: Area, tint: u32) {
        self.sprite(texture, texture.whole(), r, tint);
    }

    /// A part of a sheet (in its pixels).
    pub fn sprite(&mut self, texture: UiTexture, part: Area, r: Area, tint: u32) {
        if self.unseen(r) {
            return;
        }
        let exact = whole(r) && whole(part) && r[2..] == part[2..];
        let shape = if exact { 0 } else { self.part(texture, part) };
        self.cutting(texture, part, shape, r, tint);
    }

    /// Whether a rectangle draws nothing, so that it need not have an entry in the table.
    fn unseen(&self, r: Area) -> bool {
        let [low, _, high, _] = corners_of(r);
        empty(r) || self.hides(low, high)
    }

    /// The table entry that keeps the neighbours of a part out of it.
    fn part(&mut self, texture: UiTexture, part: Area) -> u32 {
        match limit(texture, part) {
            ALL => 0,
            limit => self.shape(PART, [0.; 4], 1., limit),
        }
    }

    fn cutting(&mut self, texture: UiTexture, part: Area, shape: u32, r: Area, tint: u32) {
        if !empty(r) {
            let (pos, uv) = (corners_of(r), corners_of(part));
            self.quad(Some((texture, false)), shape, pos, uv, CENTRE, [tint; 4]);
        }
    }

    /// A part of a sheet on any four corners: left top, right top, right bottom, left bottom of the part.
    pub fn sprite_at(&mut self, texture: UiTexture, part: Area, corners: [Point; 4], tint: u32) {
        let (uv, shape) = (corners_of(part), self.part(texture, part));
        self.quad(
            Some((texture, false)),
            shape,
            corners,
            uv,
            CENTRE,
            [tint; 4],
        );
    }

    /// A part of a sheet with rounded corners. A radius of half the side makes it a disc.
    pub fn image_rounded(
        &mut self,
        texture: UiTexture,
        part: Area,
        r: Area,
        radius: f32,
        tint: u32,
    ) {
        self.boxed(Some((texture, part)), r, radius, 0., [tint; 4]);
    }

    /// A whole texture repeated over `r`. Its left top corner lies at `origin`, so neighbours with the same origin
    /// continue each other. `scale`: output pixels for one of its pixels.
    pub fn tile(&mut self, texture: UiTexture, r: Area, origin: Point, scale: f32, tint: u32) {
        if empty(r) {
            return;
        }
        let pos = corners_of(r);
        let uv = pos.map(|p| [(p[0] - origin[0]) / scale, (p[1] - origin[1]) / scale]);
        self.quad(Some((texture, true)), 0, pos, uv, CENTRE, [tint; 4]);
    }

    /// A frame of nine parts. `cut`: the fixed borders left, top, right, bottom in pixels of the sheet, drawn `scale`
    /// times as large; the rest is stretched.
    pub fn nine(
        &mut self,
        texture: UiTexture,
        part: Area,
        cut: [f32; 4],
        r: Area,
        scale: f32,
        tint: u32,
    ) {
        if self.unseen(r) {
            return;
        }
        // The four lines of each axis, in the sheet and on the screen. Borders shrink when there is no room.
        let lines = |k: usize| {
            let (a, b) = (cut[k], cut[k + 2]);
            let fit = (r[k + 2] / ((a + b) * scale)).min(1.) * scale;
            let (from, to) = (part[k], r[k]);
            (
                [from, from + a, from + part[k + 2] - b, from + part[k + 2]],
                [to, to + a * fit, to + r[k + 2] - b * fit, to + r[k + 2]],
            )
        };
        let ((u, x), (v, y)) = (lines(0), lines(1));
        let shape = self.part(texture, part);
        for j in 0..3 {
            for i in 0..3 {
                let to = [x[i], y[j], x[i + 1] - x[i], y[j + 1] - y[j]];
                let from = [u[i], v[j], u[i + 1] - u[i], v[j + 1] - v[j]];
                self.cutting(texture, from, shape, to, tint);
            }
        }
    }

    /// A line of any direction that ends exactly at `a` and `b`. `soft`: the width of its edge, 1 is sharp.
    pub fn line(&mut self, a: Point, b: Point, width: f32, soft: f32, colour: u32) {
        let (width, colour) = hair(width, colour);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        if len <= 0. {
            return;
        }
        let edge = soft.max(1.);
        let (t, reach) = ([d[0] / len, d[1] / len], edge * 0.5 + 0.5);
        let (l, w) = (len * 0.5, width * 0.5);
        let m = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let local = corners_of(grown([-l, -w, len, width], reach));
        let pos = local.map(|[x, y]| [m[0] + t[0] * x - t[1] * y, m[1] + t[1] * x + t[0] * y]);
        let shape = self.shape(BOX, [l, w, 0., 0.], edge, ALL);
        self.quad(None, shape, pos, CENTRE, local, [colour; 4]);
    }

    pub fn disc(&mut self, centre: Point, radius: f32, colour: u32) {
        self.boxed(None, around(centre, radius), radius, 0., [colour; 4]);
    }

    /// A ring of `width` inside `radius`.
    pub fn ring(&mut self, centre: Point, radius: f32, width: f32, colour: u32) {
        let (width, colour) = hair(width, colour);
        self.boxed(None, around(centre, radius), radius, width, [colour; 4]);
    }

    /// A part of a ring, clockwise from `from` to `to`. Angles in radians, 0 is at the top. For timers.
    pub fn arc(&mut self, centre: Point, radius: f32, width: f32, from: f32, to: f32, colour: u32) {
        if to - from >= TAU {
            return self.ring(centre, radius, width, colour);
        }
        let (width, colour) = hair(width.min(radius), colour);
        self.sweep(centre, radius - width, radius, from, to, colour);
    }

    fn sweep(&mut self, centre: Point, inner: f32, radius: f32, from: f32, to: f32, colour: u32) {
        let sweep = to - from;
        if !(sweep > 0. && radius > 0.) {
            return;
        }
        let (sin, cos) = (sweep * 0.5).sin_cos();
        let shape = self.shape(
            ARC,
            [(radius + inner) * 0.5, (radius - inner) * 0.5, cos, sin],
            1.,
            ALL,
        );
        // The formula wants the middle of the opening on its second axis.
        let (s, c) = ((from + to) * 0.5).sin_cos();
        let pos = corners_of(grown(around(centre, radius), 1.));
        let local = pos.map(|p| {
            let (x, y) = (p[0] - centre[0], p[1] - centre[1]);
            [x * c + y * s, x * s - y * c]
        });
        self.quad(None, shape, pos, CENTRE, local, [colour; 4]);
    }

    /// A slice of a disc, clockwise. For cooldowns.
    pub fn slice(&mut self, centre: Point, radius: f32, from: f32, to: f32, colour: u32) {
        if to - from >= TAU {
            return self.disc(centre, radius, colour);
        }
        // Half a pixel beyond the centre, or a pinhole would be left there.
        self.sweep(centre, -0.5, radius, from, to, colour);
    }

    /// A diamond in `r`, with a border inside its edge (width 0: none).
    pub fn diamond(&mut self, r: Area, fill: u32, width: f32, border: u32) {
        let mut one = |r: Area, width: f32, colour: u32| {
            let size = [r[2] * 0.5, r[3] * 0.5, 0., width];
            self.soft(None, r, 1., DIAMOND, size, 1., [colour; 4]);
        };
        // The edge moved inwards is the same diamond, smaller.
        let inwards = 2. * under(width, border) * r[2].hypot(r[3]) / (r[2] * r[3]).max(0.01);
        let k = (1. - inwards).max(0.);
        let m = middle(r);
        let (w, h) = (r[2] * k, r[3] * k);
        one([m[0] - w * 0.5, m[1] - h * 0.5, w, h], 0., fill);
        if width > 0. {
            let (width, border) = hair(width, border);
            one(r, width, border);
        }
    }

    /// A rectangle with rounded corners and a border inside its edge (width 0: none).
    pub fn rounded(&mut self, r: Area, radius: f32, fill: u32, width: f32, border: u32) {
        self.rounded_gradient(r, radius, [fill; 4], width, border);
    }

    /// [`UiFrame::rounded`] with a fill colour in each corner.
    pub fn rounded_gradient(
        &mut self,
        r: Area,
        radius: f32,
        fill: [u32; 4],
        width: f32,
        border: u32,
    ) {
        // The fill ends under the border, or it would shine through the soft edge.
        let inset = under(width, border);
        self.boxed(None, grown(r, -inset), (radius - inset).max(0.), 0., fill);
        if width > 0. {
            let (width, border) = hair(width, border);
            self.boxed(None, r, radius, width, [border; 4]);
        }
    }

    /// A soft shadow: the box `r` with its edge faded over `blur` pixels to both sides. Move `r` for an offset.
    pub fn shadow(&mut self, r: Area, radius: f32, blur: f32, colour: u32) {
        let blur = blur.max(0.5);
        let half = [r[2] * 0.5, r[3] * 0.5];
        let size = [
            half[0],
            half[1],
            radius.clamp(0., half[0].min(half[1]).max(0.)),
            0.,
        ];
        self.soft(None, r, blur, BOX, size, blur * 2., [colour; 4]);
    }

    /// Light around `r`, strongest at its edge and gone after `reach` pixels. Nothing is drawn inside.
    pub fn glow(&mut self, r: Area, radius: f32, reach: f32, colour: u32) {
        let half = [r[2] * 0.5, r[3] * 0.5];
        let size = [
            half[0],
            half[1],
            radius.clamp(0., half[0].min(half[1]).max(0.)),
            0.,
        ];
        self.soft(None, r, reach + 1., GLOW, size, reach.max(1.), [colour; 4]);
    }

    /// A convex shape with a soft edge, for arrows and marks. Corners in any direction of turning.
    pub fn polygon(&mut self, points: &[Point], colour: u32) {
        let n = points.len();
        if n < 3 {
            return;
        }
        let cross = |i: usize| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - a[1] * b[0]
        };
        let turn = if (0..n).map(cross).sum::<f32>() < 0. {
            -1.
        } else {
            1.
        };
        let outward = |i: usize| {
            let (a, b) = (points[i % n], points[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]).max(1e-6) * turn;
            [d[1] / l, -d[0] / l]
        };
        let mut s = std::mem::take(&mut self.scratch);
        s.corners.clear();
        s.indices.clear();
        let full = self.ink(colour);
        for (i, &p) in points.iter().enumerate() {
            // Half a pixel along both neighbours, limited at sharp tips.
            let (a, b) = (outward(i + n - 1), outward(i));
            let k = 0.5 / (1. + a[0] * b[0] + a[1] * b[1]).max(0.25);
            let m = [(a[0] + b[0]) * k, (a[1] + b[1]) * k];
            for (side, colour) in [(-1., full), (1., [0; 4])] {
                s.corners.push(Corner {
                    pos: [p[0] + m[0] * side, p[1] + m[1] * side],
                    uv: [0.; 2],
                    local: [0.; 2],
                    colour,
                    shape: 0,
                });
            }
            let (here, next) = (i as u32 * 2, ((i + 1) % n) as u32 * 2);
            if i >= 2 {
                s.indices.extend([0, here - 2, here]);
            }
            s.indices
                .extend([here, here + 1, next + 1, here, next + 1, next]);
        }
        self.mesh(None, &s.corners, &s.indices);
        self.scratch = s;
    }

    /// A strip through cross-sections that may differ in width and colour (a path on the ground seen by the camera).
    /// The long sides are soft, the ends are cut straight. With a texture, one of its pixels is one unit of
    /// [`Bend::along`], it repeats along the way and its height fills the width.
    pub fn strip(&mut self, texture: Option<UiTexture>, bends: &[Bend], dash: Option<Dash>) {
        let mut cuts = std::mem::take(&mut self.scratch.cuts);
        cuts.clear();
        cuts.extend(bends.iter().map(|b| {
            let d = [b.right[0] - b.left[0], b.right[1] - b.left[1]];
            let wide = d[0].hypot(d[1]);
            let (width, colour) = hair(wide, b.colour);
            Cut {
                middle: [b.left[0] + d[0] * 0.5, b.left[1] + d[1] * 0.5],
                side: [d[0] / wide.max(1e-6), d[1] / wide.max(1e-6)],
                half: width * 0.5,
                along: b.along,
                slant: 0.,
                colour,
            }
        }));
        self.cuts(texture, &cuts, dash);
        self.scratch.cuts = cuts;
    }

    /// A line through many points with one width and mitred bends.
    pub fn path(&mut self, points: &[Point], width: f32, colour: u32, dash: Option<Dash>) {
        let (width, colour) = hair(width, colour);
        let mut cuts = std::mem::take(&mut self.scratch.cuts);
        cuts.clear();
        let step = |a: Point, b: Point| {
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]);
            (l > 1e-3).then(|| ([d[0] / l, d[1] / l], l))
        };
        let (mut along, mut before): (f32, Option<Point>) = (0., None);
        for (i, &p) in points.iter().enumerate() {
            if i > 0 && step(points[i - 1], p).is_none() {
                continue;
            }
            let after = points[i + 1..].iter().find_map(|&q| step(p, q));
            let (a, b) = match (before, after) {
                (Some(a), b) => (a, b.map_or(a, |b| b.0)),
                (None, Some((b, _))) => (b, b),
                (None, None) => break,
            };
            // The bend is cut along the line between both sides, not longer than twice the width.
            let k = 1. / (1. + a[0] * b[0] + a[1] * b[1]).max(0.5);
            let side = [-(a[1] + b[1]) * k, (a[0] + b[0]) * k];
            // Once with the length counted along the way here, once along the way on: dashes stay straight.
            for d in before.into_iter().chain(after.map(|b| b.0)) {
                cuts.push(Cut {
                    middle: p,
                    side,
                    half: width * 0.5,
                    along,
                    slant: side[0] * d[0] + side[1] * d[1],
                    colour,
                });
            }
            along += after.map_or(0., |b| b.1);
            before = after.map(|b| b.0);
        }
        self.cuts(None, &cuts, dash);
        self.scratch.cuts = cuts;
    }

    fn cuts(&mut self, texture: Option<UiTexture>, cuts: &[Cut], dash: Option<Dash>) {
        if cuts.len() < 2 {
            return;
        }
        let size = dash.map_or([0.; 4], |d| [(d.on + d.off).max(0.), d.on, d.shift, 0.]);
        let tall = texture.map_or(0., |t| t.size().1 as f32);
        // The texture repeats along the way only: across it, the soft edge must not reach the other side.
        let limit = texture.map_or(ALL, |_| inner(0., tall).map(|v| (v as u32) << 16));
        let shape = self.shape(STRIP, size, 1., limit) | texture.map_or(0, |t| t.flags());
        let mut s = std::mem::take(&mut self.scratch);
        s.corners.clear();
        s.indices.clear();
        for (i, c) in cuts.iter().enumerate() {
            let colour = self.ink(c.colour);
            for end in [-1., 1.] {
                // One pixel more for the soft edge.
                let x = end * (c.half + 1.);
                s.corners.push(Corner {
                    pos: [c.middle[0] + c.side[0] * x, c.middle[1] + c.side[1] * x],
                    uv: [c.along + c.slant * x, (0.5 + x / c.half * 0.5) * tall],
                    local: [x, c.half],
                    colour,
                    shape,
                });
            }
            if i > 0 {
                let k = i as u32 * 2;
                s.indices.extend([k - 2, k - 1, k + 1, k - 2, k + 1, k]);
            }
        }
        self.mesh(texture.map(|t| (t, true)), &s.corners, &s.indices);
        self.scratch = s;
    }

    /// Limits everything to a rectangle (rounded to whole pixels) inside the present clip, until [`UiFrame::pop_clip`].
    pub fn push_clip(&mut self, [x, y, w, h]: Area) {
        self.clips.push(self.clip);
        let [x0, y0, x1, y1] = self.clip.bounds;
        // The casts take what lies outside to the edge.
        self.clip.bounds = [
            x0.max(x.round() as u32),
            y0.max(y.round() as u32),
            x1.min((x + w).round() as u32),
            y1.min((y + h).round() as u32),
        ];
    }

    /// A clip with rounded corners and a soft edge.
    pub fn push_rounded_clip(&mut self, r: Area, radius: f32) {
        let [x, y] = [r[0].floor(), r[1].floor()];
        self.push_clip([x, y, (r[0] + r[2]).ceil() - x, (r[1] + r[3]).ceil() - y]);
        let half = [r[2] * 0.5, r[3] * 0.5];
        let round = Round {
            centre: middle(r),
            half,
            radius: radius.clamp(0., half[0].min(half[1]).max(0.)),
            pad: [0.; 3],
        };
        if self.rounds.len() == 1 || self.rounds.last() != Some(&round) {
            self.rounds.push(round);
        }
        self.clip.round = (self.rounds.len() - 1) as u32;
    }

    /// A round clip, for the minimap.
    pub fn push_round_clip(&mut self, centre: Point, radius: f32) {
        self.push_rounded_clip(around(centre, radius), radius);
    }

    pub fn pop_clip(&mut self) {
        debug_assert!(!self.clips.is_empty(), "pop_clip without push_clip");
        if let Some(c) = self.clips.pop() {
            self.clip = c;
        }
    }

    /// The present clip in whole pixels: left, top, right, bottom.
    pub fn clip(&self) -> Clip {
        self.clip
    }

    /// Fades everything that follows, on top of the present fading, until [`UiFrame::pop_alpha`].
    pub fn push_alpha(&mut self, alpha: f32) {
        self.alphas.push(self.alpha);
        self.alpha *= alpha.clamp(0., 1.);
    }

    pub fn pop_alpha(&mut self) {
        debug_assert!(!self.alphas.is_empty(), "pop_alpha without push_alpha");
        if let Some(a) = self.alphas.pop() {
            self.alpha = a;
        }
    }
}

fn around([x, y]: Point, radius: f32) -> Area {
    [x - radius, y - radius, 2. * radius, 2. * radius]
}

/// How far the fill stays back from the edge below a border: to its middle, below a translucent one entirely.
fn under(width: f32, border: u32) -> f32 {
    match border >> 24 {
        0 => 0.,
        255 if width >= 1. => width * 0.5,
        _ => width,
    }
}
