//! Mouse coordinate mapping: window coordinates and the scenarios' virtual screen to game-resolution pixels.

/// The scenarios' virtual screen (scenario format §6.4): 640 × 480, origin top left, y down.
pub const VIRTUAL_SIZE: (u32, u32) = (640, 480);

/// The part of the window that shows the game image, in window coordinates (the units of SDL's mouse positions).
/// The renderer sets it when it letterboxes; by default it is the whole window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Viewport {
    /// The whole window.
    pub fn full(window_width: u32, window_height: u32) -> Self {
        // Window sizes are far below f32's exact integer range.
        Viewport {
            x: 0.0,
            y: 0.0,
            width: window_width as f32,
            height: window_height as f32,
        }
    }
}

/// The rectangle `[x, y, width, height]` of an `outer` area (pixels) that shows a `game`-sized image: the largest
/// one with the image's aspect ratio, centred (black bars on the two other sides). Sizes are rounded down, offsets
/// rounded down; an empty area or image gives the whole area.
pub fn fit_rect(outer: (u32, u32), game: (u32, u32)) -> [u32; 4] {
    let (ow, oh) = (u64::from(outer.0), u64::from(outer.1));
    let (gw, gh) = (u64::from(game.0), u64::from(game.1));
    if ow == 0 || oh == 0 || gw == 0 || gh == 0 {
        return [0, 0, outer.0, outer.1];
    }
    let (w, h) = if ow * gh >= oh * gw {
        // Wider than the image: bars left and right.
        ((oh * gw / gh).max(1), oh)
    } else {
        (ow, (ow * gh / gw).max(1))
    };
    // Both fit in the outer size, so in u32.
    let n = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    [n((ow - w) / 2), n((oh - h) / 2), n(w), n(h)]
}

/// A window position to game pixels: the viewport is stretched over the game resolution, the result rounded down and
/// clamped to the game screen (a pointer outside the image stays on its edge).
pub fn window_to_game(x: f32, y: f32, viewport: Viewport, game: (u32, u32)) -> (i32, i32) {
    let axis = |p: f32, origin: f32, extent: f32, size: u32| -> i32 {
        if size == 0 || extent <= 0.0 || !p.is_finite() {
            return 0;
        }
        let max = i32::try_from(size - 1).unwrap_or(i32::MAX);
        let v = ((p - origin) * size as f32 / extent).floor();
        // `as` saturates for out-of-range floats; the clamp keeps the value on screen.
        (v as i32).clamp(0, max)
    };
    (
        axis(x, viewport.x, viewport.width, game.0),
        axis(y, viewport.y, viewport.height, game.1),
    )
}

/// The same without rounding: the place keeps its part of a pixel. It stays inside the game screen.
pub fn place_in_game(x: f32, y: f32, viewport: Viewport, game: (u32, u32)) -> (f32, f32) {
    let axis = |p: f32, origin: f32, extent: f32, size: u32| -> f32 {
        if size == 0 || extent <= 0.0 || !p.is_finite() {
            return 0.0;
        }
        let last = size as f32 - 1.0 / 64.0;
        ((p - origin) * size as f32 / extent).clamp(0.0, last)
    };
    (
        axis(x, viewport.x, viewport.width, game.0),
        axis(y, viewport.y, viewport.height, game.1),
    )
}

/// A point of the virtual 640 × 480 screen to game pixels (exact integer scaling, rounded down, clamped).
pub fn virtual_to_game(x: i32, y: i32, game: (u32, u32)) -> (i32, i32) {
    let axis = |v: i32, virt: u32, size: u32| -> i32 {
        if size == 0 {
            return 0;
        }
        let scaled = i64::from(v) * i64::from(size) / i64::from(virt);
        let max = i64::from(size - 1);
        i32::try_from(scaled.clamp(0, max)).unwrap_or(0)
    };
    (
        axis(x, VIRTUAL_SIZE.0, game.0),
        axis(y, VIRTUAL_SIZE.1, game.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_between_two_pixels_is_kept_and_stays_in_the_game() {
        // Twice as large as the game, with bars of 10 pixels at the sides.
        let v = Viewport {
            x: 10.,
            y: 0.,
            width: 1280.,
            height: 960.,
        };
        let game = (640, 480);
        assert_eq!(place_in_game(11., 3., v, game), (0.5, 1.5));
        for (x, y) in [(11., 3.), (700.9, 959.), (-5., 5000.), (0., 0.)] {
            let (a, b) = place_in_game(x, y, v, game);
            assert!((0. ..640.).contains(&a) && (0. ..480.).contains(&b));
            // The whole pixel is the one the old call gives.
            assert_eq!((a as i32, b as i32), window_to_game(x, y, v, game));
        }
        assert_eq!(place_in_game(f32::NAN, 1., v, (0, 480)), (0., 0.5));
    }
}
