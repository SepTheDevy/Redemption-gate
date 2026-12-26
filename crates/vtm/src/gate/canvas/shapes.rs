//! Plain shapes: boxes, lines, discs and pictures.
use super::*;

impl Canvas<'_> {
    pub fn rect(&mut self, r: [impl Num; 4], c: u32) {
        let area = self.area(r);
        self.kit.room.note(area);
        #[cfg(test)]
        ink::fill(self.logical(area), c);
        self.kit.frame.rect(area, c);
    }
    /// A box whose colour changes from the top to the bottom.
    pub fn slope(&mut self, r: [impl Num; 4], top: u32, bottom: u32) {
        let area = self.area(r);
        self.kit.room.note(area);
        #[cfg(test)]
        ink::fill(self.logical(area), ink::between(top, bottom));
        self.kit.frame.gradient(area, [top, top, bottom, bottom]);
    }
    /// A box whose colour changes from the left to the right.
    pub fn fall(&mut self, r: [impl Num; 4], left: u32, right: u32) {
        let area = self.area(r);
        self.kit.frame.gradient(area, [left, right, right, left]);
    }
    pub fn border(&mut self, r: [impl Num; 4], c: u32) {
        let (area, width) = (self.area(r), self.thin(1.));
        self.kit.room.note(area);
        #[cfg(test)]
        ink::frame(self.logical(area));
        self.kit.frame.border(area, width, c);
    }
    /// A line from the middle of one unit to the middle of the other.
    pub fn line(&mut self, a: (impl Num, impl Num), b: (impl Num, impl Num), c: u32) {
        // Places from a sine miss a straight line by the last digit. Such a
        // line would be slanted, or lie a pixel beside its like.
        let near = |v: f32| (v * 256.).round() / 256.;
        let (a, b) = (
            (near(a.0.f()), near(a.1.f())),
            (near(b.0.f()), near(b.1.f())),
        );
        if a.0 == b.0 || a.1 == b.1 {
            let (x, y) = (a.0.min(b.0), a.1.min(b.1));
            self.rect([x, y, (a.0 - b.0).abs() + 1., (a.1 - b.1).abs() + 1.], c);
            return;
        }
        let (from, to) = (self.at(a.0 + 0.5, a.1 + 0.5), self.at(b.0 + 0.5, b.1 + 0.5));
        let width = (self.unit * 0.9).max(1.);
        self.kit.frame.line(from, to, width, 1., c);
    }
    /// A diamond around the middle of a unit.
    pub fn diamond(&mut self, x: impl Num, y: impl Num, r: impl Num, c: u32) {
        let ([x, y], r) = (self.at(x.f() + 0.5, y.f() + 0.5), (r.f() + 0.5) * self.unit);
        let area = [x - r, y - r, 2. * r, 2. * r];
        self.kit.room.note(area);
        self.kit.frame.diamond(area, c, 0., 0);
    }
    pub fn disc(&mut self, x: impl Num, y: impl Num, r: impl Num, c: u32) {
        let middle = self.at(x.f() + 0.5, y.f() + 0.5);
        let radius = (r.f() + 0.4) * self.unit;
        let side = 2. * radius;
        self.kit
            .room
            .note([middle[0] - radius, middle[1] - radius, side, side]);
        self.kit.frame.disc(middle, radius, c);
    }
    pub fn ring(&mut self, x: impl Num, y: impl Num, r: impl Num, c: u32) {
        let middle = self.at(x.f() + 0.5, y.f() + 0.5);
        let radius = (r.f() + 0.5) * self.unit;
        self.kit.frame.ring(middle, radius, self.unit.max(1.), c);
    }
    /// Everything until [`Self::end_clip`] is only seen inside a disc.
    pub fn round_clip(&mut self, x: impl Num, y: impl Num, r: impl Num) {
        let middle = self.at(x.f() + 0.5, y.f() + 0.5);
        self.kit
            .frame
            .push_round_clip(middle, (r.f() + 0.5) * self.unit);
    }
    pub fn end_clip(&mut self) {
        self.kit.frame.pop_clip();
    }
    pub fn has_figure(&self) -> bool {
        self.kit.figure.is_some()
    }
    /// The live figure of this frame. See [`super::super::Gate::preview`].
    pub fn figure(&mut self, r: Box2) {
        let area = self.area(r);
        self.kit.room.note(area);
        match self.kit.figure {
            Some(figure) => self.kit.frame.image(figure.opaque(), area, 0xffffffff),
            None => self.kit.frame.rect(area, 0xff182126),
        }
    }
    /// Darkens a picture towards its edges, over `deep` units.
    pub fn vignette(&mut self, r: Box2, deep: i32, colour: u32) {
        let [x, y, w, h] = self.area(r);
        let d = deep as f32 * self.unit;
        let (right, bottom) = (x + w, y + h);
        let outer = [[x, y], [right, y], [right, bottom], [x, bottom]];
        let (r, b) = (right - d, bottom - d);
        let inner = [[x + d, y + d], [r, y + d], [r, b], [x + d, b]];
        for k in 0..4 {
            let next = (k + 1) % 4;
            let bend = |side: &[[f32; 2]; 4], colour| Bend {
                left: side[k],
                right: side[next],
                along: 0.,
                colour,
            };
            let bends = [bend(&outer, colour), bend(&inner, colour & 0x00ff_ffff)];
            self.kit.frame.strip(None, &bends, None);
        }
    }
    /// A colour that comes up from the bottom of a box, there with `alpha` of
    /// 255. It is strong again soon below the top.
    pub fn rise(&mut self, [x, y, w, h]: Box2, colour: u32, alpha: f32) {
        let ink = |t: f32| ((alpha * t.sqrt()) as u32) << 24 | colour & 0x00ff_ffff;
        for stops in [0., 0.05, 0.2, 0.5, 1.].windows(2) {
            let (from, to) = (stops[0], stops[1]);
            let at = |t: f32| y as f32 + t * h as f32;
            let part = [x as f32, at(from), w as f32, at(to) - at(from)];
            // Two parts share an edge, however thin they are.
            let top = snap(self.at(x, at(from))[1]);
            let bottom = snap(self.at(x, at(to))[1]);
            let [left, _, wide, _] = self.area(part);
            self.kit.frame.gradient(
                [left, top, wide, bottom - top],
                [ink(from), ink(from), ink(to), ink(to)],
            );
        }
    }

    /// A corner after the other, turning one way.
    pub fn shape(&mut self, corners: &[(f32, f32)], c: u32) {
        let mut at = [[0.; 2]; 8];
        for (to, from) in at.iter_mut().zip(corners) {
            *to = self.at(from.0, from.1);
        }
        self.kit.frame.polygon(&at[..corners.len().min(8)], c);
    }
    /// A drop with its point at `top` and its round part around `y`.
    pub fn drop(&mut self, x: i32, top: i32, y: i32, r: i32, c: u32) {
        let (x, middle, wide) = (x as f32 + 0.5, y as f32 + 0.5, r as f32 + 0.4);
        // The sides touch the disc where its edge has their direction.
        let long = middle - top as f32;
        let up = wide * wide / long;
        let side = (wide * wide - up * up).max(0.).sqrt();
        let from = middle - up;
        self.disc(x - 0.5, y, r, c);
        self.shape(&[(x, top as f32), (x + side, from), (x - side, from)], c);
    }
    /// The title picture or the film over `area`, in pixels. See [`Kit::scene`].
    pub fn scene(
        &mut self,
        key: impl std::hash::Hash,
        size: (u32, u32),
        area: Area,
        paint: impl FnOnce() -> Option<Vec<u8>>,
    ) {
        if let Some(t) = self.kit.scene(memo::sum(key), size, paint) {
            self.kit.frame.image(t, area, 0xffffffff);
        }
    }
    /// The floor of a map: `centre` of the world lies in the middle of unit
    /// `origin`, `scale` is units for one step in the world.
    pub fn ground(
        &mut self,
        map: &nav::Map,
        player: Pos,
        centre: Pos,
        origin: Point,
        scale: f32,
        r: Box2,
    ) {
        let scale = scale * self.unit;
        let area = self.area(r);
        let middle = self
            .at(origin.0 as f32 + 0.5, origin.1 as f32 + 0.5)
            .map(snap);
        // The pixel of the map that lies in the corner of the box.
        let place = [centre[0] * scale, -centre[1] * scale];
        let from = [0, 1].map(|k| (place[k].round() - (middle[k] - area[k])) as i32);
        let size = [area[2] as i32, area[3] as i32];
        let kit = &mut *self.kit;
        let ground = &mut kit.grounds[usize::from(r[2] > 200)];
        if let Some(floor) = ground.show(&mut kit.textures, map, player, scale, from, size) {
            let whole = [floor.size().0 as i32, floor.size().1 as i32];
            let start = [0, 1].map(|k| area[k] - from[k].rem_euclid(whole[k]) as f32);
            kit.frame.tile(floor, area, start, 1., 0xffffffff);
        }
    }
    /// An answer that is only worked out again when its key is another one.
    pub fn kept<T: 'static>(
        &mut self,
        name: &'static str,
        key: impl std::hash::Hash,
        make: impl FnOnce() -> T,
    ) -> std::rc::Rc<T> {
        self.kit.memo.get(name, key, make)
    }
}
