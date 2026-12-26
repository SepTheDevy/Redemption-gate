//! The bright line around what the pointer is on: what the device needs to
//! draw it, made on the CPU. Triangles are kept in the clip space of the
//! output, so the line never sees the scaler's size or its sub-pixel shift.
use crate::world3d::projection::{DeviceViewport, clip_coords};
use crate::world3d::scene::WorldView;

/// What an outlined object is. Where two kinds overlap the later one wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OutlineKind {
    Thing,
    Talk,
    Party,
    Foe,
}

/// How the line looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineLook {
    /// Real pixels of the output.
    pub width: f32,
    /// `0xAARRGGBB` in the order of [`OutlineKind`].
    pub colors: [u32; 4],
}

/// Pixels of the soft dark edge outside of the line.
pub const DARK: f32 = 2.5;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Corner {
    /// Clip x and y and the distance from the eye.
    pub at: [f32; 3],
    /// Kind (1 to 4) and strength, 8 bits each.
    pub mark: u32,
}

/// The outlined objects of one picture.
#[derive(Debug, Clone)]
pub struct OutlineFrame {
    pub(crate) look: OutlineLook,
    pub(crate) viewport: DeviceViewport,
    pub(crate) near: f32,
    pub(crate) q: f32,
    pub(crate) corners: Vec<Corner>,
    /// Pixel edges (left, top, right, bottom) of every object in the viewport.
    pub(crate) boxes: Vec<[f32; 4]>,
    view: WorldView,
}

const EMPTY: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

impl OutlineFrame {
    /// `view` in pixels of the output.
    pub fn new(view: &WorldView, look: OutlineLook) -> Self {
        Self {
            look,
            viewport: view.rect.device_viewport(),
            near: view.lens.near,
            q: view.lens.q() as f32,
            corners: Vec::new(),
            boxes: Vec::new(),
            view: view.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty()
    }

    /// Adds one object, `strength` 0 to 1, as convex polygons of world points.
    pub fn object<P: IntoIterator<Item = [f64; 3]>>(
        &mut self,
        kind: OutlineKind,
        strength: f32,
        polygons: impl IntoIterator<Item = P>,
    ) {
        let level = (strength.clamp(0., 1.) * 255.).round() as u32;
        if level == 0 {
            return;
        }
        let mark = (kind as u32 + 1) | level << 8;
        let first = self.corners.len();
        let mut edges = EMPTY;
        for polygon in polygons {
            let mut fan: [Option<Corner>; 2] = [None; 2];
            for point in polygon {
                let next = self.corner(point, mark, &mut edges);
                if let [Some(a), Some(b)] = fan {
                    self.corners.extend([a, b, next]);
                }
                fan = [fan[0].or(Some(next)), fan[0].and(Some(next))];
            }
        }
        match self.clipped(edges) {
            Some(edges) if self.corners.len() > first => self.boxes.push(edges),
            _ => self.corners.truncate(first),
        }
    }

    fn corner(&self, point: [f64; 3], mark: u32, edges: &mut [f32; 4]) -> Corner {
        let eye = self.view.camera.eye(point);
        let [x, y, _, w] = clip_coords(eye, &self.view.rect, &self.view.lens).map(|v| v as f32);
        if w < self.near {
            // Reaches behind the eye: it can be anywhere in the picture.
            *edges = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
        } else {
            let px = (x / w * 0.5 + 0.5) * self.viewport.w as f32;
            let py = (0.5 - y / w * 0.5) * self.viewport.h as f32;
            *edges = joined(*edges, [px, py, px, py]);
        }
        Corner {
            at: [x, y, w],
            mark,
        }
    }

    /// The part in the picture, with room for the line of an object just outside.
    fn clipped(&self, [l, t, r, b]: [f32; 4]) -> Option<[f32; 4]> {
        let reach = self.reach() as f32;
        let (w, h) = (self.viewport.w as f32, self.viewport.h as f32);
        let part = [
            l.floor().max(-reach),
            t.floor().max(-reach),
            r.ceil().min(w + reach),
            b.ceil().min(h + reach),
        ];
        (part[0] < part[2] && part[1] < part[3]).then_some(part)
    }

    /// Whole pixels the line and its dark edge reach out of an object.
    pub(crate) fn reach(&self) -> i32 {
        (self.look.width + DARK).ceil() as i32
    }

    /// The rectangles to draw the line in. None overlap, so no pixel gets it twice.
    pub(crate) fn areas(&self) -> Vec<[f32; 4]> {
        let reach = self.reach() as f32;
        let mut areas: Vec<[f32; 4]> = Vec::new();
        for &[l, t, r, b] in &self.boxes {
            let mut area = [l - reach, t - reach, r + reach, b + reach];
            while let Some(i) = areas.iter().position(|a| overlap(*a, area)) {
                area = joined(area, areas.swap_remove(i));
            }
            areas.push(area);
        }
        areas
    }

    /// The part of the viewport the mask has to hold.
    pub(crate) fn region(&self) -> [i32; 4] {
        self.areas()
            .into_iter()
            .fold(EMPTY, joined)
            .map(|v| v as i32)
    }
}

fn joined(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
