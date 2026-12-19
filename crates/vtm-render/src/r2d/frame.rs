//! The draw list of the 2D pass, its order in the frame and its execution on a [`RenderDevice`].
//!
//! The draw list is plain data: which layouts are open, which images their quads show, which messages and cursor are
//! visible are decided by the UI (menus, game) and handed over here already chosen.

use std::collections::HashMap;

use crate::device::{
    DeviceError, DrawCall, GammaRamp, Layer, Rect, RenderDevice, TexelFormat, TextureDesc,
    TextureId, VertexFormat, Viewport,
};

use super::image::UiImage;
use super::mapping::Output;
use super::quad::{
    FlashQuad, ImageId, PRIMITIVE, STRIDE, StateClass, TintQuad, UiQuad, UiVertex, VERTICES,
    encode_into, render_states, stage_states, vertex_format,
};

/// One open layout as drawn this frame.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LayoutDraw {
    /// Kept above the normal stack (`dialog` / `ontop` layouts, `nui` §4).
    pub on_top: bool,
    /// Drawn with a shadow pass first.
    pub shadow: bool,
    /// The layout's quads in **file** order (they are drawn in reverse, `nui` §5).
    pub quads: Vec<UiQuad>,
}

/// One screen message as drawn this frame.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MessageDraw {
    /// Creation order; messages are drawn newest first.
    pub serial: u64,
    /// Its strip quads (every message has a shadow pass).
    pub quads: Vec<UiQuad>,
}

/// The 2D part of one frame.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DrawList {
    /// Icons of the viewer's active powers (drawn first, without the half-pixel shift).
    pub icons: Vec<UiQuad>,
    /// Open layouts, oldest first (normal and on-top mixed; the order puts the on-top ones last).
    pub layouts: Vec<LayoutDraw>,
    pub messages: Vec<MessageDraw>,
    /// The cursor quad when it is shown.
    pub cursor: Option<UiQuad>,
    /// The camera flash quad, drawn after the UI quads and before the tint.
    pub flash: Option<FlashQuad>,
    pub tint: Option<TintQuad>,
    /// A new gamma ramp for the display, set after every draw of the frame.
    pub gamma: Option<GammaRamp>,
}

impl DrawList {
    /// The UI quads in frame order: power icons; layouts of the normal stack oldest first, then the on-top
    /// layouts oldest first, each as its shadow pass then its quads in reverse file order; messages newest first, each
    /// with its shadow pass; the cursor last.
    pub fn ordered(&self) -> Vec<UiQuad> {
        let mut out = Vec::new();
        self.ordered_into(&mut out, &mut Vec::new());
        out
    }

    /// [`DrawList::ordered`] into kept lists (performance phase 2d): `out` gets the quads, `msgs` is a working list of
    /// message indices; both are cleared first.
    pub fn ordered_into(&self, out: &mut Vec<UiQuad>, msgs: &mut Vec<usize>) {
        out.clear();
        out.extend_from_slice(&self.icons);
        let stack = self
            .layouts
            .iter()
            .filter(|l| !l.on_top)
            .chain(self.layouts.iter().filter(|l| l.on_top));
        for l in stack {
            if l.shadow {
                out.extend(l.quads.iter().rev().map(UiQuad::shadow));
            }
            out.extend(l.quads.iter().rev().copied());
        }
        msgs.clear();
        msgs.extend(0..self.messages.len());
        // The same stable sort on the same sequence as a list of the messages themselves: the same order.
        msgs.sort_by_key(|&i| std::cmp::Reverse(self.messages[i].serial));
        for &i in msgs.iter() {
            let m = &self.messages[i];
            out.extend(m.quads.iter().map(UiQuad::shadow));
            out.extend(m.quads.iter().copied());
        }
        out.extend(self.cursor);
    }
}

/// A texture for a UI image: its levels (level 0 first; all of one format) and a generation counter that the owner
/// bumps whenever the pixels change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiTexture {
    pub levels: Vec<UiImage>,
    pub generation: u64,
}

impl UiTexture {
    pub fn single(image: UiImage) -> UiTexture {
        UiTexture {
            levels: vec![image],
            generation: 0,
        }
    }

    pub fn desc(&self) -> Option<TextureDesc> {
        let l0 = self.levels.first()?;
        Some(TextureDesc {
            width: l0.width,
            height: l0.height,
            levels: self.levels.len() as u32,
            format: l0.format,
        })
    }
}

/// Where the renderer finds the texture of an image.
pub trait ImageSource {
    fn texture(&self, id: ImageId) -> Option<&UiTexture>;
}

impl ImageSource for HashMap<ImageId, UiTexture> {
    fn texture(&self, id: ImageId) -> Option<&UiTexture> {
        self.get(&id)
    }
}

/// What kind of image a 2D texture holds; it fixes the texture format and levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureKind {
    /// A layout background or a cursor from a file: `R5G6B5` from a 24-bit file, `A1R5G5B5` otherwise; 1 level.
    File { depth24: bool },
    /// A composed layout background: the format of that background; 1 level.
    Composed { background: TexelFormat },
    /// A screen-message strip: `A1R5G5B5`; 1 level.
    MessageStrip,
    /// An icon from `ui/Icons` drawn as a quad: `A1R5G5B5` with the mip levels the texture path gives it.
    Icon { levels: u32 },
    /// The tint quad's white texture (`R5G6B5`, 4 levels).
    Tint,
}

impl TextureKind {
    /// (format, levels) in the 16-bit texture mode.
    pub fn format_levels(self) -> (TexelFormat, u32) {
        match self {
            TextureKind::File { depth24: true } => (TexelFormat::R5G6B5, 1),
            TextureKind::File { depth24: false } => (TexelFormat::A1R5G5B5, 1),
            TextureKind::Composed { background } => (background, 1),
            TextureKind::MessageStrip => (TexelFormat::A1R5G5B5, 1),
            TextureKind::Icon { levels } => (TexelFormat::A1R5G5B5, levels),
            TextureKind::Tint => (TexelFormat::R5G6B5, 4),
        }
    }
}

/// One group of draws of a frame as `frame_order.tsv` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// 3D in a viewport (`None` = the full output).
    Scene(Option<(u32, u32)>),
    /// UI quads.
    Ui,
    /// The full-screen tint quad.
    Tint,
}

/// The parts of a frame in the order of §2: the 3D scene in its viewport, the 3D panel views, the UI quads, the tint.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct FramePlan {
    /// Size of the scene viewport (`Some(full size)` normalises to the full output), `None` when no scene is drawn.
    pub scene: Option<(u32, u32)>,
    /// Sizes of the panel viewports, in drawing order.
    pub panels: Vec<(u32, u32)>,
    pub ui: bool,
    pub tint: bool,
}

impl FramePlan {
    /// The groups of the frame in drawing order.
    pub fn groups(&self, out: &Output) -> Vec<Group> {
        let full = (out.width, out.height);
        let mut g = Vec::new();
        if let Some(s) = self.scene {
            g.push(Group::Scene((s != full).then_some(s)));
        }
        g.extend(self.panels.iter().map(|&p| Group::Scene(Some(p))));
        if self.ui {
            g.push(Group::Ui);
        }
        if self.tint {
            g.push(Group::Tint);
        }
        g
    }

    /// The groups as `frame_order.tsv` writes them (`3D`, `3D@vpWxH`, `U`, `F`, space separated).
    pub fn sequence(&self, out: &Output) -> String {
        self.groups(out)
            .iter()
            .map(|g| match g {
                Group::Scene(None) => "3D".to_string(),
                Group::Scene(Some((w, h))) => format!("3D@vp{w}x{h}"),
                Group::Ui => "U".to_string(),
                Group::Tint => "F".to_string(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Executes draw lists on a device: creates and uploads one texture per UI image (again, whole, after a change of
/// its generation), sets the 2D states and draws in the order of §2. It never clears: the frame keeps what the back
/// buffer holds.
#[derive(Debug)]
pub struct UiRenderer {
    next_id: TextureId,
    textures: HashMap<ImageId, (TextureId, u64, TextureDesc)>,
    /// Kept working lists (performance phase 2d: a frame of the 2D pass allocates nothing): the quads in frame
    /// order, the message order, one draw's vertex bytes, and the vertex format of every 2D draw.
    order: Vec<UiQuad>,
    msgs: Vec<usize>,
    bytes: Vec<u8>,
    format: VertexFormat,
}

impl UiRenderer {
    /// A renderer whose textures take device identifiers from `first_texture_id` upwards (keep the range apart from
    /// the scene's).
    pub fn new(first_texture_id: TextureId) -> UiRenderer {
        UiRenderer {
            next_id: first_texture_id,
            textures: HashMap::new(),
            order: Vec::new(),
            msgs: Vec::new(),
            bytes: Vec::with_capacity(VERTICES * STRIDE),
            format: vertex_format(),
        }
    }

    /// Releases the texture of an image that is no longer used.
    pub fn release(&mut self, dev: &mut dyn RenderDevice, image: ImageId) {
        if let Some((id, _, _)) = self.textures.remove(&image) {
            dev.release_texture(id);
        }
    }

    fn ensure(
        &mut self,
        dev: &mut dyn RenderDevice,
        image: ImageId,
        images: &dyn ImageSource,
    ) -> Result<TextureId, DeviceError> {
        let tex = images
            .texture(image)
            .ok_or_else(|| DeviceError::Invalid(format!("no UI image {image}")))?;
        let desc = tex
            .desc()
            .ok_or_else(|| DeviceError::Invalid(format!("UI image {image} has no level")))?;
        let id = match self.textures.get(&image) {
            Some(&(id, gen_, d)) if d == desc && gen_ == tex.generation => return Ok(id),
            Some(&(id, _, d)) if d == desc => id,
            other => {
                if let Some(&(old, _, _)) = other {
                    dev.release_texture(old);
                }
                let id = self.next_id;
                self.next_id += 1;
                dev.create_texture(id, desc)?;
                id
            }
        };
        for (l, img) in tex.levels.iter().enumerate() {
            // Rows as stored: image row 0 (its bottom row) is texture row 0, at v = 0.
            dev.upload_texture(
                id,
                l as u32,
                Rect {
                    x: 0,
                    y: 0,
                    w: img.width,
                    h: img.height,
                },
                &img.data,
            )?;
        }
        self.textures.insert(image, (id, tex.generation, desc));
        Ok(id)
    }

    fn draw_quad(
        &mut self,
        dev: &mut dyn RenderDevice,
        image: ImageId,
        vs: &[UiVertex; 4],
        images: &dyn ImageSource,
    ) -> Result<(), DeviceError> {
        let id = self.ensure(dev, image, images)?;
        dev.set_texture(0, Some(id));
        encode_into(vs, &mut self.bytes);
        dev.draw(&DrawCall {
            primitive: PRIMITIVE,
            format: &self.format,
            stride: STRIDE,
            vertex_count: VERTICES,
            vertices: &self.bytes,
            indices: None,
        });
        Ok(())
    }

    /// Draws the 2D part of a frame into the device's back buffer, on the UI layer, with the
    /// viewport set to the full output; then sets the gamma ramp, if the list has one (§13: the device applies it
    /// to the displayed frame only, never to UI images).
    pub fn render(
        &mut self,
        dev: &mut dyn RenderDevice,
        list: &DrawList,
        images: &dyn ImageSource,
    ) -> Result<(), DeviceError> {
        let (w, h) = dev.size();
        let out = Output::new(w, h);
        dev.set_layer(Layer::Ui);
        dev.set_viewport(Viewport {
            x: 0,
            y: 0,
            w,
            h,
            min_z: 0.0,
            max_z: 1.0,
        });
        let mut quads = std::mem::take(&mut self.order);
        list.ordered_into(&mut quads, &mut self.msgs);
        let drawn = if quads.is_empty() {
            Ok(())
        } else {
            apply_states(dev, StateClass::Ui);
            quads
                .iter()
                .try_for_each(|q| self.draw_quad(dev, q.image, &q.vertices(&out), images))
        };
        self.order = quads;
        drawn?;
        if let Some(f) = &list.flash {
            apply_states(dev, StateClass::Flash);
            self.draw_quad(dev, f.image, &f.vertices(&out), images)?;
        }
        if let Some(t) = &list.tint {
            apply_states(dev, StateClass::Tint);
            self.draw_quad(dev, t.image, &t.vertices(&out), images)?;
        }
        if let Some(ramp) = &list.gamma {
            dev.set_gamma_ramp(ramp);
        }
        Ok(())
    }
}

/// Sets the states of a 2D state class on a device.
pub fn apply_states(dev: &mut dyn RenderDevice, class: StateClass) {
    for rs in render_states(class) {
        dev.set_render_state(rs);
    }
    for (stage, st) in stage_states(class) {
        dev.set_stage_state(stage, st);
    }
}
