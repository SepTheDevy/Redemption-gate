//! The pixels of the interface's textures, kept on the processor side.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use crate::device::DeviceError;

/// The largest width and height of a texture.
pub const MAX_SIDE: u32 = 4096;
/// Changes remembered one by one. A device that is further behind gets the whole texture.
const REMEMBERED: usize = 256;

/// Unique in the program, so that lists, stores and textures of different owners never meet by accident.
pub(super) fn fresh_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Names a texture for its whole life, also after [`UiTextures::replace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UiTextureId(u64);

/// A texture to draw with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiTexture {
    id: UiTextureId,
    size: (u32, u32),
    opaque: bool,
}

impl UiTexture {
    pub fn id(self) -> UiTextureId {
        self.id
    }
    pub fn size(self) -> (u32, u32) {
        self.size
    }
    /// The whole texture as a part of itself.
    pub fn whole(self) -> super::Area {
        [0., 0., self.size.0 as f32, self.size.1 as f32]
    }
    /// The same texture without its alpha: every pixel counts as solid. For pictures of 3D views.
    pub fn opaque(self) -> Self {
        Self {
            opaque: true,
            ..self
        }
    }
    pub(super) fn flags(self) -> u32 {
        super::TEXTURED | if self.opaque { super::OPAQUE } else { 0 }
    }
}

pub(crate) struct Item {
    pub size: (u32, u32),
    /// Drawn by the graphics card. There are no pixels here.
    pub target: bool,
    /// Premultiplied RGBA, rows from the top.
    pub pixels: Vec<u8>,
    /// The change that made the texture as it is now.
    pub revision: u64,
    /// Everything before this change is no longer remembered part by part.
    base: u64,
    changes: Vec<(u64, [u32; 4])>,
}

impl Item {
    /// The parts (left, top, width, height) that changed after `seen`; `None`: send everything.
    pub fn changes_since(&self, seen: u64) -> Option<impl Iterator<Item = [u32; 4]> + '_> {
        (seen >= self.base).then(|| {
            self.changes
                .iter()
                .filter(move |(r, _)| *r > seen)
                .map(|(_, part)| *part)
        })
    }

    fn remember(&mut self, revision: u64, part: [u32; 4]) {
        self.revision = revision;
        // Letters fill a sheet side by side: neighbours become one part.
        if let Some((r, last)) = self.changes.last_mut() {
            let area = |[_, _, w, h]: [u32; 4]| u64::from(w) * u64::from(h);
            let (x, y) = (last[0].min(part[0]), last[1].min(part[1]));
            let right = (last[0] + last[2]).max(part[0] + part[2]);
            let bottom = (last[1] + last[3]).max(part[1] + part[3]);
            let both = [x, y, right - x, bottom - y];
            if area(both) * 2 <= (area(*last) + area(part)) * 3 {
                (*r, *last) = (revision, both);
                return;
            }
        }
        if self.changes.len() == REMEMBERED {
            self.base = self.changes[REMEMBERED / 2 - 1].0;
            self.changes.drain(..REMEMBERED / 2);
        }
        self.changes.push((revision, part));
    }
}

/// All textures of one owner. A device looks at it when it draws and sends what is new.
pub struct UiTextures {
    id: u64,
    revision: u64,
    items: HashMap<UiTextureId, Item>,
    alive: Arc<()>,
}

impl Default for UiTextures {
    fn default() -> Self {
        Self::new()
    }
}

fn check(w: u32, h: u32, bytes: Option<usize>) -> Result<(), DeviceError> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(DeviceError::Invalid(format!("interface texture {w}x{h}")));
    }
    match bytes {
        Some(n) if n != (w * h * 4) as usize => Err(DeviceError::Invalid(format!(
            "interface texture {w}x{h}: {n} bytes"
        ))),
        _ => Ok(()),
    }
}

impl UiTextures {
    pub fn new() -> Self {
        Self {
            id: fresh_id(),
            revision: 0,
            items: HashMap::new(),
            alive: Arc::new(()),
        }
    }

    fn put(&mut self, id: UiTextureId, size: (u32, u32), pixels: Vec<u8>, target: bool) {
        self.revision += 1;
        self.items.insert(
            id,
            Item {
                size,
                target,
                pixels,
                revision: self.revision,
                base: self.revision,
                changes: Vec::new(),
            },
        );
    }

    /// A texture from premultiplied RGBA, rows from the top.
    pub fn create(&mut self, w: u32, h: u32, pixels: Vec<u8>) -> Result<UiTexture, DeviceError> {
        check(w, h, Some(pixels.len()))?;
        let id = UiTextureId(fresh_id());
        self.put(id, (w, h), pixels, false);
        Ok(self.handle(id, (w, h)))
    }

    /// A transparent texture to be filled part by part.
    pub fn create_empty(&mut self, w: u32, h: u32) -> Result<UiTexture, DeviceError> {
        check(w, h, None)?;
        self.create(w, h, vec![0; (w * h * 4) as usize])
    }

    /// A texture that the graphics card draws ([`crate::RenderDevice::begin_ui_target`]).
    pub fn target(&mut self, w: u32, h: u32) -> Result<UiTexture, DeviceError> {
        check(w, h, None)?;
        let id = UiTextureId(fresh_id());
        self.put(id, (w, h), Vec::new(), true);
        Ok(self.handle(id, (w, h)))
    }

    fn handle(&self, id: UiTextureId, size: (u32, u32)) -> UiTexture {
        UiTexture {
            id,
            size,
            opaque: false,
        }
    }

    /// New content under the same name, also of another size. Draw with the returned one from now on.
    pub fn replace(
        &mut self,
        texture: UiTexture,
        w: u32,
        h: u32,
        pixels: Vec<u8>,
    ) -> Result<UiTexture, DeviceError> {
        check(w, h, Some(pixels.len()))?;
        if !self.items.contains_key(&texture.id) {
            return Err(DeviceError::Invalid("unknown interface texture".into()));
        }
        self.put(texture.id, (w, h), pixels, false);
        Ok(UiTexture {
            size: (w, h),
            ..texture
        })
    }

    /// Writes premultiplied RGBA into the part `[left, top, width, height]`.
    pub fn write(
        &mut self,
        texture: UiTexture,
        part: [u32; 4],
        pixels: &[u8],
    ) -> Result<(), DeviceError> {
        let [x, y, w, h] = part;
        let Some(item) = self.items.get_mut(&texture.id).filter(|i| !i.target) else {
            return Err(DeviceError::Invalid("unknown interface texture".into()));
        };
        check(w, h, Some(pixels.len()))?;
        let fits = |at: u32, len: u32, all: u32| at.checked_add(len).is_some_and(|e| e <= all);
        if !fits(x, w, item.size.0) || !fits(y, h, item.size.1) {
            return Err(DeviceError::Invalid(format!(
                "part {part:?} of an interface texture {:?}",
                item.size
            )));
        }
        let (row, stride) = (w as usize * 4, item.size.0 as usize * 4);
        for (i, line) in pixels.chunks_exact(row).enumerate() {
            let at = (y as usize + i) * stride + x as usize * 4;
            item.pixels[at..at + row].copy_from_slice(line);
        }
        self.revision += 1;
        item.remember(self.revision, part);
        Ok(())
    }

    /// Forgets a texture. What still draws with it draws nothing.
    pub fn remove(&mut self, texture: UiTexture) {
        if self.items.remove(&texture.id).is_some() {
            self.revision += 1;
        }
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn items(&self) -> &HashMap<UiTextureId, Item> {
        &self.items
    }
    /// Dies with the store, so that a device can let go of its textures.
    pub(crate) fn life(&self) -> Weak<()> {
        Arc::downgrade(&self.alive)
    }
}

/// Premultiplied RGBA from straight `0xAARRGGBB` words.
pub fn premultiply(argb: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(argb.len() * 4);
    for p in argb {
        let [a, r, g, b] = p.to_be_bytes();
        let c = |v: u8| ((u32::from(v) * u32::from(a) + 127) / 255) as u8;
        out.extend([c(r), c(g), c(b), a]);
    }
    out
}
