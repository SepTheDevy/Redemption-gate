//! What the keys are at: ivory corners, unlike any light of the pointer.
use super::{Paint, Rect, hue::*};

impl Paint<'_, '_> {
    /// Corners around the block that the keys belong to.
    pub fn focus(&mut self, [x, y, w, h]: Rect) {
        let r = [x - 5., y - 5., w + 10., h + 10.];
        let long = (w.min(h) * 0.3).clamp(7., 16.);
        let one = self.one();
        let wide = [r[0] - one, r[1] - one, r[2] + 2. * one, r[3] + 2. * one];
        self.corners(wide, long + 2. * one, 2. + 2. * one, NIGHT);
        self.corners(r, long, 2., IVORY);
    }
}
