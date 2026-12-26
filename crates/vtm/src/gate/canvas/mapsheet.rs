//! The picture of the large map. It is made elsewhere, piece by piece; here it
//! only goes up as a texture when it is a new one, and is drawn.
use super::*;

impl Canvas<'_> {
    /// Keeps the picture of `key` in place of the one before. `bytes` are
    /// premultiplied, row by row.
    pub(in crate::gate) fn map_upload(&mut self, key: u64, [w, h]: [u32; 2], bytes: Vec<u8>) {
        if let Some((_, old)) = self.kit.mapsheet.take() {
            self.kit.textures.remove(old);
        }
        self.kit.mapsheet = self.kit.textures.create(w, h, bytes).ok().map(|t| (key, t));
    }
    /// Draws the picture of `key` into a box of units. False when it is gone.
    pub(in crate::gate) fn map_sheet(&mut self, key: u64, [x, y, w, h]: [f32; 4]) -> bool {
        let Some((_, texture)) = self.kit.mapsheet.filter(|m| m.0 == key) else {
            return false;
        };
        let ([left, top], unit) = (self.at(x, y), self.unit);
        let area = [left, top, w * unit, h * unit];
        self.kit.frame.image(texture, area, 0xffff_ffff);
        true
    }
}
