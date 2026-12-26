//! Grounds, edges and lines: the materials all other blocks are made of.
use super::{Paint, Rect, blend, faint, hue::*};
use render::ui2d::{Area, snap as snap_px};

/// Colours from above to below, or from the left to the right.
pub(super) type Stops<'t> = &'t [(f32, u32)];

/// The silver of a chief window, across the whole frame.
const SILVERS: [(f32, u32); 8] = [
    (0., 0xfff3f2f8),
    (0.14, 0xff8d8b9c),
    (0.27, 0xffd5d3df),
    (0.44, 0xff5f5d6c),
    (0.58, 0xffa9a7b6),
    (0.74, 0xff6b6978),
    (0.88, 0xffdcdae5),
    (1., 0xff7a7889),
];
fn silver_at(t: f32) -> u32 {
    let i = SILVERS.iter().position(|s| s.0 >= t).unwrap_or(7).max(1);
    let (a, b) = (SILVERS[i - 1], SILVERS[i]);
    blend(a.1, b.1, (t - a.0) / (b.0 - a.0))
}

/// The colours of a block that can be pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::gate) struct Edge {
    /// The light of the pointer, 0 to 1.
    pub hot: f32,
    pub sunk: bool,
    /// Chosen, or the main answer.
    pub on: bool,
    pub off: bool,
}
impl Edge {
    pub fn ground(self) -> [u32; 2] {
        let still = match self {
            _ if self.sunk => return [0xff3e0c1b, 0xff531125],
            _ if self.off => return [0xff23212b, 0xff191720],
            _ if self.on => [0xff64182f, 0xff440d1f],
            _ => [0xff2b2834, 0xff1b1922],
        };
        let hot = [0xff782a41, 0xff571c2e];
        [0, 1].map(|k| blend(still[k], hot[k], self.hot))
    }
    pub fn line(self) -> u32 {
        match self {
            _ if self.off => 0xff3a3845,
            _ => blend(if self.on { SILVER } else { 0xff5b5968 }, IVORY, self.hot),
        }
    }
    pub fn text(self) -> u32 {
        match self {
            _ if self.off => 0xff8d8a9a,
            _ if self.on => IVORY,
            _ => blend(SILVER, IVORY, self.hot),
        }
    }
}

impl Paint<'_, '_> {
    /// One whole pixel in units: the width of all fine lines.
    pub fn one(&self) -> f32 {
        self.c.hair() / self.c.unit()
    }
    pub fn fill(&mut self, r: Rect, c: u32) {
        let area = self.c.area(r);
        self.c.frame().rect(area, c);
    }
    /// A line of one pixel inside the edge of a box.
    pub fn border(&mut self, r: Rect, c: u32) {
        let (area, one) = (self.c.area(r), self.c.hair());
        self.c.frame().border(area, one, c);
    }
    /// A line of `n` pixels outside the edge, `off` pixels away from it.
    pub fn around(&mut self, r: Rect, off: f32, n: f32, c: u32) {
        let (area, one) = (self.c.area(r), self.c.hair());
        let area = grown(area, (off + n) * one);
        self.c.frame().border(area, n * one, c);
    }
    /// Colours from above to below.
    pub fn fall(&mut self, r: Rect, stops: Stops) {
        let [x, y, w, h] = self.c.area(r);
        for ab in stops.windows(2) {
            let ((a, from), (b, to)) = (ab[0], ab[1]);
            let (top, end) = (snap_px(y + h * a), snap_px(y + h * b));
            self.c
                .frame()
                .gradient([x, top, w, end - top], [from, from, to, to]);
        }
    }
    /// Colours from the left to the right.
    pub fn run(&mut self, r: Rect, stops: Stops) {
        let [x, y, w, h] = self.c.area(r);
        for ab in stops.windows(2) {
            let ((a, from), (b, to)) = (ab[0], ab[1]);
            let (left, end) = (snap_px(x + w * a), snap_px(x + w * b));
            self.c
                .frame()
                .gradient([left, y, end - left, h], [from, to, to, from]);
        }
    }
    /// The ground of everything that can be pressed, with its edge and the
    /// light on its upper side.
    pub fn slab(&mut self, r: Rect, edge: Edge) {
        let [a, b] = edge.ground();
        self.fall(r, &[(0., a), (1., b)]);
        let [x, y, w, h] = self.c.area(r);
        let one = self.c.hair();
        let light = [x + one, y + one, w - 2. * one, one];
        if edge.sunk {
            let deep = (h * 0.3).min(5. * self.c.unit());
            let dark = [0x90000000, 0x90000000, 0, 0];
            self.c.frame().gradient([x, y, w, deep], dark);
        } else if !edge.off {
            self.c.frame().rect(light, 0x22ffffff);
        }
        let line = edge.line();
        self.c.frame().border([x, y, w, h], one, line);
        if edge.on && !edge.sunk {
            self.c
                .frame()
                .border(grown([x, y, w, h], -one), one, 0xff07060b);
        }
    }
    /// A hollow for grids and lists.
    pub fn well(&mut self, r: Rect) {
        self.fill(r, 0x9e050409);
        let [x, y, w, h] = self.c.area(r);
        let deep = snap_px((8. * self.c.unit()).min(h / 2.));
        let dark = [0x80000000, 0x80000000, 0, 0];
        self.c.frame().gradient([x, y, w, deep], dark);
        self.border(r, 0xff3a3845);
    }
    /// The dark box of a text field or a number.
    pub(super) fn pit(&mut self, r: Rect, line: u32) {
        self.fill(r, 0xd906050a);
        let [x, y, w, h] = self.c.area(r);
        let deep = snap_px((6. * self.c.unit()).min(h / 2.));
        let dark = [0xa0000000, 0xa0000000, 0, 0];
        self.c.frame().gradient([x, y, w, deep], dark);
        self.border(r, line);
    }
    /// Marble below a veil. The larger the veil, the quieter the ground.
    pub(super) fn stone(&mut self, r: Rect, veil: u32) {
        self.c.stone(r, 0xffffffff);
        self.fill(r, veil);
    }
    /// The shadow below a surface.
    pub(super) fn shade(&mut self, r: Rect, down: f32, soft: f32, by: f32) {
        let u = self.c.unit();
        let [x, y, w, h] = self.c.area(r);
        // The design measures the whole way of the fade, the shape half of it.
        let blur = soft * u / 2.;
        self.c
            .frame()
            .shadow([x, y + down * u, w, h], 0., blur, faint(0xff000000, by));
    }
    /// A soft dark breath behind words that stand free over the world, so that
    /// they are read over bright stone as well.
    pub fn breath(&mut self, r: Rect) {
        self.shade(r, 0., 26., 0.5);
    }
    /// The bevelled silver frame of a chief window: outside the box, four units
    /// wide, the light running across all of it.
    pub(super) fn moulding(&mut self, r: Rect) {
        let one = self.c.hair();
        let area = grown(self.c.area(r), one);
        let deep = snap_px(4. * self.c.unit()).max(2.);
        let out = grown(area, deep);
        self.c.frame().border(grown(out, one), one, NIGHT);
        self.c.frame().border(area, one, NIGHT);
        let [x, y, w, h] = out;
        let all = w + h;
        // Along each side the light changes with the way from the corner.
        for (from, long, side) in [(0., w, 0), (h, w, 2), (0., h, 3), (w, h, 1)] {
            let mut cuts = vec![0.];
            cuts.extend(
                SILVERS
                    .iter()
                    .map(|s| s.0 * all - from)
                    .filter(|v| *v > 0. && *v < long),
            );
            cuts.push(long);
            for ab in cuts.windows(2) {
                let (a, b) = (snap_px(ab[0]), snap_px(ab[1]));
                let (p, q) = (silver_at((from + a) / all), silver_at((from + b) / all));
                let (r, colours) = match side {
                    0 => ([x + a, y, b - a, deep], [p, q, q, p]),
                    2 => ([x + a, y + h - deep, b - a, deep], [p, q, q, p]),
                    3 => ([x, y + a, deep, b - a], [p, p, q, q]),
                    _ => ([x + w - deep, y + a, deep, b - a], [p, p, q, q]),
                };
                self.c.frame().gradient(r, colours);
            }
        }
        // A thin light above and a shadow below make it round.
        let mid = grown(out, -snap_px(deep * 0.25));
        self.c.frame().border(mid, one, 0x38ffffff);
        self.c.frame().border(grown(area, one), one, 0x60000000);
    }
    /// Two engraved lines and garnets in the corners, inside a box.
    pub(super) fn engraving(&mut self, r: Rect, corner: f32) {
        let area = self.c.area(r);
        let (one, u) = (self.c.hair(), self.c.unit());
        let gap = snap_px(3. * u).max(2. * one);
        let near = grown(area, -gap);
        self.c.frame().border(near, one, 0xff6d6b7b);
        self.c.frame().border(grown(near, -one), one, 0x90000000);
        let k = corner / 42.;
        let reach = snap_px(24. * k * u);
        let gem = 5. * k.max(0.72);
        let [x, y, w, h] = near;
        for (cx, cy, dx, dy) in [
            (x, y, 1., 1.),
            (x + w, y, -1., 1.),
            (x, y + h, 1., -1.),
            (x + w, y + h, -1., -1.),
        ] {
            // The cut across the corner and its brighter ends.
            let bar = |a: f32, b: f32, long: f32, thick: f32, flat: bool| -> Area {
                let (lx, ly) = if flat { (long, thick) } else { (thick, long) };
                let left = if dx > 0. { cx + a } else { cx - a - lx };
                let top = if dy > 0. { cy + b } else { cy - b - ly };
                [left, top, lx, ly]
            };
            for r in [
                bar(0., 0., reach, one, true),
                bar(0., 0., reach, one, false),
            ] {
                self.c.frame().rect(r, 0xffc9c7d6);
            }
            let step = snap_px(4. * k.max(0.7) * u);
            let less = reach * 0.62;
            for r in [
                bar(step, step, less, one, true),
                bar(step, step, less, one, false),
            ] {
                self.c.frame().rect(r, 0xff77758a);
            }
            let slant = |a: f32| {
                (
                    [cx + dx * a, cy + dy * one / 2.],
                    [cx + dx * one / 2., cy + dy * a],
                )
            };
            for (a, c) in [
                (reach * 0.94, 0xff8e8d9d),
                (reach * 0.94 - 3. * u * k, 0xff4f4d5b),
            ] {
                let (p, q) = slant(a);
                self.c.frame().line(p, q, one, 1., c);
            }
        }
        let [x, y, w, h] = r;
        let at = (gap + one) / u + 2.5 * k.max(0.8);
        for (gx, gy) in [
            (x + at, y + at),
            (x + w - at, y + at),
            (x + at, y + h - at),
            (x + w - at, y + h - at),
        ] {
            self.garnet(gx, gy, gem);
        }
    }
    /// A round garnet in its silver mount around a point.
    pub fn garnet(&mut self, x: f32, y: f32, radius: f32) {
        // The mark is made for whole units; the scope turns them into parts.
        let whole = 4.;
        let unit = self.c.unit();
        let scope = super::Scope {
            unit: Some(unit * radius / whole),
            ..Default::default()
        };
        let [px, py] = self.c.at(x, y);
        self.c.scoped(scope, |c| {
            let u = c.unit();
            let [ox, oy] = c.at(0, 0);
            c.gem((px - ox) / u - 0.5, (py - oy) / u - 0.5, 4);
        });
    }
    /// A quiet box for small surfaces: tooltip, menu, list, card.
    pub fn sheet(&mut self, r: Rect) {
        self.shade(r, 10., 34., 0.75);
        self.around(r, 0., 1., NIGHT);
        self.around(r, 1., 1., RIM);
        self.around(r, 2., 1., NIGHT);
        self.stone(r, 0xb807060b);
        self.border(r, RIM);
        self.engraving(r, 24.);
    }
    /// The strong frame of a window, for a box that is none.
    pub fn stand(&mut self, r: Rect) {
        self.shade(r, 24., 60., 0.72);
        self.shade(r, 6., 16., 0.6);
        self.moulding(r);
        self.stone(r, 0x4d09080e);
        self.engraving(r, 42.);
    }
    /// A framed panel of the main screen: stone, engraved line, garnets.
    pub fn panel(&mut self, r: Rect) {
        self.shade(r, 6., 20., 0.6);
        self.around(r, 0., 1., NIGHT);
        self.stone(r, 0x5c09080e);
        self.border(r, RIM);
        self.engraving(r, 26.);
    }
    /// A line between two groups that fades to the right.
    pub fn rule(&mut self, x: f32, y: f32, w: f32) {
        self.run([x, y, w, 1.], &[(0., 0xff7b798b), (1., 0xff3a3845)]);
    }
    pub fn hair_line(&mut self, x: f32, y: f32, w: f32) {
        self.fill([x, y, w, 1.], 0xff57546a);
    }
    /// The middle of a frame that is drawn over a chosen thing.
    pub(super) fn glow(&mut self, r: Rect, c: u32, by: f32) {
        let u = self.c.unit();
        let area = grown(self.c.area(r), 2. * self.c.hair());
        self.c.frame().glow(area, 0., 9. * u, faint(c, by));
    }
}

/// A box in pixels, larger on all sides.
pub(super) fn grown([x, y, w, h]: Area, by: f32) -> Area {
    [x - by, y - by, w + 2. * by, h + 2. * by]
}
