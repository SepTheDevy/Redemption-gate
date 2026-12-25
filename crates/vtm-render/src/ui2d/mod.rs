//! The interface as textured shapes in real pixels.
//!
//! # Guide
//!
//! **What it is.** The interface is painted anew in every frame, but into a list, not into a picture. A [`UiFrame`]
//! holds corners, indices and batches in strict painting order: what is called later lies on top. The device draws
//! the list after DLSS and after everything done to the world, at the size of the output, so a line is as sharp as
//! the screen. Positions are output pixels from the top left, `f32`, y down. The caller does the scaling.
//!
//! ```text
//! let mut textures = UiTextures::new();                    // once: owns the pixels of all sheets
//! let icons = textures.create(1024, 1024, rgba)?;          // premultiplied RGBA8, up to 4096 x 4096
//! let mut frame = UiFrame::new();                          // once: the memory is used again
//!
//! frame.begin(dev.size());                                 // every frame
//! frame.shadow([40., 40., 300., 200.], 6., 18., 0xa0000000);
//! frame.tile(marble, [40., 40., 300., 200.], [0., 0.], 1., 0xffffffff);
//! frame.sprite(icons, [64., 0., 64., 64.], [52., 52., 64., 64.], 0xffffffff);
//! frame.arc([84., 84.], 30., 4., 0., 0.7 * TAU, 0xffb01e39);
//! dev.draw_ui(&frame, &textures);
//! ```
//!
//! **Colours** go in as straight `0xAARRGGBB` words, as the painter always used them. The list stores them
//! premultiplied, and so do the textures ([`premultiply`]). That is what keeps edges over the world free of dark rims.
//! A colour with alpha 0 draws nothing: it does not erase. For an opening, do not paint there. For letters keep the
//! coverage in all four channels of the sheet and give the letter colour as the tint.
//!
//! **Batches.** Neighbours with the same texture and the same clip join by themselves. Plain and soft shapes need no
//! texture and join with whatever is beside them, so frames, bars and letters from one sheet are one draw call. A new
//! batch starts where the sheet or the clip changes: keep letters and small icons on one sheet.
//!
//! **Sharp edges.** [`UiFrame::rect`] and the pictures have hard edges: give whole pixels ([`snap`]). A picture is
//! exact when it is drawn at its own size on whole pixels. There are no smaller levels: bake a sheet at the size at
//! which it is shown. The parts of a sheet may touch: none ever shows its neighbour, at any size. A negative width or
//! height of the *part* mirrors it; a place without width or height draws nothing. All other shapes come from distance
//! formulas, have an edge of one pixel at every size and may stand between pixels.
//!
//! **Clips** nest ([`UiFrame::push_clip`], [`UiFrame::pop_clip`]) and are whole pixels. A rounded or round clip
//! ([`UiFrame::push_round_clip`]) has a soft edge; of several round clips inside each other the innermost counts, with
//! the straight bounds of the outer ones. What lies outside the clip is left out of the list, so a long list may
//! simply be painted whole. [`UiFrame::push_alpha`] fades everything until [`UiFrame::pop_alpha`].
//!
//! **Textures** live in [`UiTextures`] on the processor side, rows from the top (the images of `r2d` run from the
//! bottom). A device compares what it has with the store at each
//! draw and sends only what changed. After a new device everything is sent again without help. Nothing here depends
//! on the size of the output, so resizing needs no care beyond [`UiFrame::begin`] with the new size.
//!
//! **Pictures made by the graphics card** (portraits, the live figure, the minimap): make a texture with
//! [`UiTextures::target`], then
//!
//! ```text
//! if dev.begin_ui_target(face, &textures, 0xff000000) {    // the texture is the output now, dev.size() is its size
//!     view.rect = [0., 0., 640., 480.];                    // the whole target, whatever its size
//!     w3d.render_menu_view(dev, &mut view);                // or dev.draw_ui(&map, &textures)
//!     dev.end_ui_target();
//! }
//! frame.image_rounded(face.opaque(), [0., 0., 96., 96.], [20., 20., 96., 96.], 48., 0xffffffff);
//! ```
//!
//! Nothing is read back. Do it outside the world view (before the level is drawn or after it). 3D views leave no
//! usable alpha behind: use [`UiTexture::opaque`]. A list drawn into a cleared target keeps its transparency.
//! [`RenderDevice::ui_target_ready`](crate::RenderDevice::ui_target_ready) says whether this device has drawn it yet.
//!
//! **Without a graphics card** [`soft::Picture::paint`] draws the same list by the same formulas into RGBA. It is the
//! reference for tests and golden pictures. A target has no pixels there and shows as flat grey ([`soft::NO_PIXELS`]).
//!
//! **Colour path.** The list is blended into the 8-bit back buffer without any conversion, exactly like the interface
//! rectangle of `r2d`, and goes through the same gamma pass. Captures contain it. The renderer has no HDR output.

mod build;
pub mod soft;
#[cfg(test)]
pub(crate) mod tests;
mod textures;

use bytemuck::{Pod, Zeroable};

pub use build::{Bend, Dash};
pub use textures::{MAX_SIDE, UiTexture, UiTextureId, UiTextures, premultiply};

/// A place in output pixels.
pub type Point = [f32; 2];
/// Left, top, width and height in output pixels (or, for a part of a sheet, in its pixels).
pub type Area = [f32; 4];

/// One corner of a triangle, as the graphics card reads it (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Corner {
    pub pos: Point,
    /// The place in the texture in its pixels. A dashed strip without texture has its length there.
    pub uv: Point,
    /// The place inside the soft shape in output pixels, from its centre.
    pub local: Point,
    /// Premultiplied RGBA.
    pub colour: [u8; 4],
    /// The entry of the shape table (0: no soft shape) with [`TEXTURED`] and [`OPAQUE`].
    pub shape: u32,
}

/// The corner's triangle reads the batch's texture.
pub const TEXTURED: u32 = 1 << 31;
/// The texture's alpha is not used.
pub const OPAQUE: u32 = 1 << 30;
/// The bits of the entry in the shape table.
pub const SHAPE_MASK: u32 = OPAQUE - 1;

/// A soft shape. The meaning of `size` by `kind`:
/// box, glow: half width, half height, corner radius, border width (0 filled);
/// diamond: half width, half height, unused, border width; arc: middle radius, half width, cosine and sine of half
/// the opening; strip: dash and gap together (0 solid), dash, offset, unused.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Shape {
    pub size: [f32; 4],
    /// The width of the edge in pixels, half of it outside. 1 is sharp, more is soft.
    pub edge: f32,
    pub kind: u32,
    /// The lowest and the highest place in the texture that is read, so that neighbours in the sheet do not mix in.
    /// Eighths of its pixels, across in the low 16 bits and down in the high ones. Where the highest is 0, all is read.
    pub limit: [u32; 2],
}

pub const BOX: u32 = 0;
pub const DIAMOND: u32 = 1;
pub const ARC: u32 = 2;
pub const STRIP: u32 = 3;
pub const GLOW: u32 = 4;
/// No soft shape, only a limited part of a texture.
pub const PART: u32 = 5;

/// A rounded clip: centre, half size and corner radius.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Round {
    pub centre: Point,
    pub half: Point,
    pub radius: f32,
    pub pad: [f32; 3],
}

/// Indices drawn with one texture and one clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batch {
    /// `None` when no corner of the batch reads a texture.
    pub texture: Option<UiTextureId>,
    /// The texture repeats beyond its edges.
    pub repeat: bool,
    pub clip: Clip,
    pub first: u32,
    pub count: u32,
}

/// Where a batch may draw: whole pixels left, top, right, bottom and the entry in the table of rounded clips (0: none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Clip {
    pub bounds: [u32; 4],
    pub round: u32,
}

impl Clip {
    fn is_empty(&self) -> bool {
        self.bounds[0] >= self.bounds[2] || self.bounds[1] >= self.bounds[3]
    }
}

/// The interface of one frame. See the [module](self) for how to use it.
#[derive(Clone, Debug)]
pub struct UiFrame {
    id: u64,
    size: (u32, u32),
    corners: Vec<Corner>,
    indices: Vec<u32>,
    /// Entry 0 is a filler so that 0 can mean "none".
    shapes: Vec<Shape>,
    rounds: Vec<Round>,
    batches: Vec<Batch>,
    clip: Clip,
    clips: Vec<Clip>,
    alpha: f32,
    alphas: Vec<f32>,
    scratch: build::Scratch,
}

impl Default for UiFrame {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for UiFrame {
    /// Whether both lists draw the same picture (the memory is compared, not the look).
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size
            && self.batches == other.batches
            && bytemuck::cast_slice::<_, u8>(&self.corners)
                == bytemuck::cast_slice::<_, u8>(&other.corners)
            && self.indices == other.indices
            && self.shapes == other.shapes
            && self.rounds == other.rounds
    }
}

impl UiFrame {
    pub fn new() -> Self {
        Self {
            id: textures::fresh_id(),
            size: (0, 0),
            corners: Vec::new(),
            indices: Vec::new(),
            shapes: vec![Shape::zeroed()],
            rounds: vec![Round::zeroed()],
            batches: Vec::new(),
            clip: Clip::default(),
            clips: Vec::new(),
            alpha: 1.,
            alphas: Vec::new(),
            scratch: Default::default(),
        }
    }

    /// Starts an empty list for an output of this size. The memory of the last one is kept.
    pub fn begin(&mut self, size: (u32, u32)) {
        self.size = size;
        self.corners.clear();
        self.indices.clear();
        self.shapes.truncate(1);
        self.rounds.truncate(1);
        self.batches.clear();
        self.clips.clear();
        self.alphas.clear();
        self.alpha = 1.;
        self.clip = Clip {
            bounds: [0, 0, size.0, size.1],
            round: 0,
        };
    }

    /// The same for the whole life of the list: a device finds the memory of the last frame by it.
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn size(&self) -> (u32, u32) {
        self.size
    }
    pub fn is_empty(&self) -> bool {
        self.batches.is_empty()
    }
    pub fn corners(&self) -> &[Corner] {
        &self.corners
    }
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }
    pub fn rounds(&self) -> &[Round] {
        &self.rounds
    }
    pub fn batches(&self) -> &[Batch] {
        &self.batches
    }
    /// The bytes a graphics card needs for the whole list.
    pub fn bytes(&self) -> usize {
        size_of_val(&self.corners[..])
            + size_of_val(&self.indices[..])
            + size_of_val(&self.shapes[..])
            + size_of_val(&self.rounds[..])
    }

    /// Adds triangles at the end of the list. `indices` count from the first of `corners`.
    fn mesh(&mut self, texture: Option<(UiTexture, bool)>, corners: &[Corner], indices: &[u32]) {
        if self.clip.is_empty() || corners.iter().all(|c| c.colour == [0; 4]) {
            return;
        }
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for c in corners {
            if !finite([c.pos, c.uv, c.local]) {
                return;
            }
            for k in 0..2 {
                low[k] = low[k].min(c.pos[k]);
                high[k] = high[k].max(c.pos[k]);
            }
        }
        if self.hides(low, high) {
            return;
        }
        let first = self.indices.len() as u32;
        let base = self.corners.len() as u32;
        self.corners.extend_from_slice(corners);
        self.indices.extend(indices.iter().map(|i| base + i));
        let count = indices.len() as u32;
        let (texture, repeat) = match texture {
            Some((t, repeat)) => (Some(t.id()), repeat),
            None => (None, false),
        };
        if let Some(last) = self.batches.last_mut()
            && last.clip == self.clip
            && (texture.is_none()
                || last.texture.is_none()
                || (last.texture, last.repeat) == (texture, repeat))
        {
            if texture.is_some() {
                (last.texture, last.repeat) = (texture, repeat);
            }
            last.count += count;
            return;
        }
        self.batches.push(Batch {
            texture,
            repeat,
            clip: self.clip,
            first,
            count,
        });
    }

    /// Whether nothing of the box from `low` to `high` lies inside the clip.
    fn hides(&self, low: Point, high: Point) -> bool {
        let [x0, y0, x1, y1] = self.clip.bounds.map(|v| v as f32);
        !(high[0] > x0 && high[1] > y0 && low[0] < x1 && low[1] < y1)
    }

    /// The table entry of a shape. Equal neighbours share one.
    fn shape(&mut self, kind: u32, size: [f32; 4], edge: f32, limit: [u32; 2]) -> u32 {
        let shape = Shape {
            size,
            edge: edge.max(0.01),
            kind,
            limit,
        };
        if self.shapes.len() == 1 || self.shapes.last() != Some(&shape) {
            self.shapes.push(shape);
        }
        (self.shapes.len() - 1) as u32
    }

    /// The premultiplied colour of a straight `0xAARRGGBB` word under the present fading.
    fn ink(&self, argb: u32) -> [u8; 4] {
        let [a, r, g, b] = argb.to_be_bytes();
        let a = (f32::from(a) * self.alpha + 0.5) as u32;
        let c = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
        [c(r), c(g), c(b), a as u8]
    }
}

/// Whether none of the numbers has every bit of its exponent set. All are
/// looked at without a branch: this is asked for every corner.
fn finite(points: [Point; 3]) -> bool {
    const TOP: u32 = 0x7f80_0000;
    let numbers = points.as_flattened().iter();
    numbers.fold(true, |ok, v| ok & (v.to_bits() & TOP != TOP))
}

/// The nearest whole pixel.
pub fn snap(v: f32) -> f32 {
    v.round()
}

/// The first and last byte that differ, in steps of 4096 bytes, up to the length of `new`; `None` when nothing in
/// `new` differs from the start of `old`.
pub(crate) fn changed_range(old: &[u8], new: &[u8]) -> Option<std::ops::Range<usize>> {
    const STEP: usize = 4096;
    let same = |i: usize| {
        let end = (i + STEP).min(new.len());
        old.get(i..end) == Some(&new[i..end])
    };
    let blocks = new.len().div_ceil(STEP);
    let first = (0..blocks).find(|&b| !same(b * STEP))?;
    let last = (first..blocks).rev().find(|&b| !same(b * STEP))?;
    Some(first * STEP..((last + 1) * STEP).min(new.len()))
}
