//! Icons, each brought once to the pixels of the size it is shown in.
use super::{stone::grey, *};
use crate::gate::ui::picture::{Baked, Order, bake};

impl Canvas<'_> {
    /// The pixels of a box that keeps its size wherever it stands.
    fn slot(&self, [x, y, w, h]: [impl Num; 4]) -> Area {
        let [left, top] = self.at(x, y).map(snap);
        let long = |v: f32| (v * self.unit).round().max(1.);
        [left, top, long(w.f()), long(h.f())]
    }
    /// Has the icons and the marble made ahead, so that no first window waits
    /// for them. Costs nothing here and belongs into every frame.
    pub fn prepare(&mut self) {
        self.kit.prepare(self.files, self.unit);
    }
    /// An icon in the full box without a rim.
    pub fn icon(&mut self, name: &str, r: [impl Num; 4], level: f32) {
        if let Some(key) = boots::key(name) {
            self.stamp(key, r, level, Some(SILVER));
        } else {
            self.stamp(name, r, level, None);
        }
    }
    /// An icon with a thin rim in the colour of its kind.
    pub fn emblem(&mut self, name: &str, r: [impl Num; 4], level: f32, tint: u32) {
        self.stamp(name, r, level, Some(tint));
    }
    fn stamp(&mut self, name: &str, r: [impl Num; 4], level: f32, tint: Option<u32>) {
        if r[2].f() <= 0. || r[3].f() <= 0. {
            return;
        }
        self.stamp_at(name, self.slot(r), level, tint);
    }
    fn stamp_at(&mut self, name: &str, area: Area, level: f32, tint: Option<u32>) {
        let want = Wanted {
            name,
            size: (area[2] as u32, area[3] as u32),
            rim: if tint.is_some() { self.unit } else { 0. },
            // A light icon is baked, a dark one is only tinted.
            gain: level.max(1.),
        };
        let Some(stamp) = self.kit.stamp(self.files, want) else {
            return;
        };
        self.kit.room.note(area);
        let frame = &mut self.kit.frame;
        if let (Some(rim), Some(tint)) = (stamp.rim, tint) {
            let tint = shade(tint | 0xff000000, level.min(1.));
            frame.sprite(rim.sheet, rim.part, area, tint);
        }
        frame.sprite(stamp.ink.sheet, stamp.ink.part, area, grey(level));
    }
    /// The pixels of an icon, for a use outside of the frame.
    pub fn baked(&self, name: &str, size: (u32, u32)) -> Option<Baked> {
        let order = Order {
            size,
            margin: 0.,
            gain: 1.,
        };
        bake(&self.files.picture(name)?, order)
    }
    /// The pointer, exactly where it is and not on the next unit.
    pub fn arrow(&mut self, name: &str) {
        let [x, y] = self.view.pointer.map(snap);
        let long = |v: f32| (v * self.unit).round().max(1.);
        let area = [x, y, long(23.), long(26.)];
        self.stamp_at(name, area, 1., None);
    }
    /// A pointer that was drawn here. `tip` is the place that points, as a
    /// share of its side.
    pub fn own_arrow(&mut self, key: u16, tip: [f32; 2], paint: impl FnOnce(u32) -> Vec<u8>) {
        let side = (26. * self.unit).round().clamp(12., 128.);
        let spot = self.kit.small((key, side as u16), || paint(side as u32));
        if let Some(s) = spot {
            let [x, y] = self.view.pointer;
            let area = [snap(x - tip[0] * side), snap(y - tip[1] * side), side, side];
            self.kit.frame.sprite(s.sheet, s.part, area, 0xffffffff);
        }
    }
    /// The live picture of a person.
    pub fn bust(&mut self, k: impl Into<Face>, r: Box2, dim: bool) -> bool {
        let face = k.into();
        let area = self.area(r);
        let figure = matches!(face, Face::Figure(_));
        let Some(texture) = self.kit.shots.get(face, figure, area[2].max(area[3])) else {
            return false;
        };
        let [x, y, w, h] = texture.whole();
        // A face is square; a narrower box shows its middle. A figure is
        // drawn for its box.
        let part = if figure {
            let cut = w * (area[2] / area[3]).min(1.);
            [x + (w - cut) / 2., y, cut, h]
        } else {
            [x, y, w, h]
        };
        self.kit.room.note(area);
        let tint = if dim { grey(0.54) } else { 0xffffffff };
        self.kit.frame.sprite(texture, part, area, tint);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::ui::picture::outline;

    #[test]
    fn armoury_all_boot_icons_have_an_outline_and_fit_the_slots() {
        let mut inks = std::collections::BTreeSet::new();
        for key in [
            "roadBootIcon",
            "vesperBootIcon",
            "steelBootIcon",
            "hunterBootIcon",
            "wharfBootIcon",
            "runnerBootIcon",
            "assaultBootIcon",
        ] {
            let face = boot(key).unwrap();
            for n in [14, 36, 49, 71, 142] {
                let order = Order {
                    size: (n, n),
                    margin: 1.,
                    gain: 1.,
                };
                let baked = bake(&face, order).unwrap();
                assert!(outline(&baked, 1.).iter().any(|&a| a > 0));
                if n == 36 {
                    assert!(inks.insert(baked.ink));
                }
            }
        }
    }
}
