//! Material data indexed by instance, geometry and primitive. A bounded atlas
//! keeps the ray queries independent of descriptor indexing support.
use super::*;
use crate::device::{FastVertex, RtMaterial};
use crate::wgpu_device::Tex;
use crate::world3d::arena::FrameArena;
use crate::world3d::facing::light_map;

#[derive(Clone, Copy)]
pub(super) struct Triangle {
    texture: Option<TextureId>,
    lightmap: Option<TextureId>,
    data: Record,
}

// Matches Surface in rt_trace.wgsl. The atlas rectangles are packed pairs
// of 16-bit pixel coordinates (origin, extent). Zero extent means absent.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct Record {
    uv: [[f32; 4]; 3],
    colours: [u32; 4],
    normal: [f32; 4],
    rects: [u32; 4],
}

impl Triangle {
    fn new(pos: [[f64; 3]; 3], uv: [[[f32; 2]; 2]; 3], rgb: [u32; 3], m: RtMaterial) -> Self {
        let v = |p: [f64; 3]| [p[0] - pos[0][0], p[1] - pos[0][1], p[2] - pos[0][2]];
        let [a, b, c] = v(pos[1]);
        let [x, y, z] = v(pos[2]);
        let n = [b * z - c * y, c * x - a * z, a * y - b * x];
        let len = n.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
        Self {
            texture: m.texture,
            lightmap: m.lightmap,
            data: Record {
                uv: uv.map(|[t, l]| {
                    let l = light_map(l);
                    [t[0] + m.offset[0], t[1] + m.offset[1], l[0], l[1]]
                }),
                colours: [rgb[0], rgb[1], rgb[2], u32::from(m.level)],
                normal: [
                    (n[0] / len) as f32,
                    (n[1] / len) as f32,
                    (n[2] / len) as f32,
                    0.,
                ],
                rects: [0; 4],
            },
        }
    }
}

impl FrameCpu {
    pub(crate) fn add_hit_vertices(
        &mut self,
        id: u32,
        vertices: &[FastVertex],
        indices: &[u32],
        texture: Option<TextureId>,
    ) {
        let g = &mut self.things[self.thing_at[&id]].1;
        let material = RtMaterial {
            texture,
            level: 255,
            ..Default::default()
        };
        for tri in indices.chunks_exact(3) {
            let v = [tri[0], tri[1], tri[2]].map(|i| vertices[i as usize]);
            g.hit_triangles.push(Triangle::new(
                v.map(|v| v.pos.map(f64::from)),
                v.map(|v| v.uv),
                v.map(|v| v.diffuse),
                material,
            ));
        }
    }
}

#[derive(Default)]
pub(super) struct HitData {
    key: Option<(u64, bool)>,
    groups: Vec<RtMaterial>,
    world: Vec<Triangle>,
    pub(super) opaque_count: u32,
    atlas: Option<Atlas>,
    records: Option<wgpu::Buffer>,
    offsets: Option<wgpu::Buffer>,
    scratch: Vec<Record>,
    bases: Vec<u32>,
    dirty: bool,
}

impl RtGpu {
    pub(crate) fn reset_materials(&mut self) {
        self.hits = Default::default();
    }

    pub(crate) fn has_mirrors(&self) -> bool {
        self.hits.key.is_some_and(|(_, mirrors)| mirrors)
    }

    pub(crate) fn set_materials(
        &mut self,
        arena: &FrameArena,
        groups: &[RtMaterial],
        mirrors: bool,
    ) {
        let Some((id, _)) = arena.static_part() else {
            return;
        };
        let Some((_, kinds)) = self.kinds.as_ref().filter(|(k, _)| *k == id) else {
            return;
        };
        let h = &mut self.hits;
        let key = Some((id, mirrors));
        if h.key == key && h.groups == groups {
            return;
        }
        h.key = key;
        h.groups.clear();
        h.groups.extend_from_slice(groups);
        h.dirty = true;
        h.world.clear();
        h.opaque_count = 0;
        for kind in [1, 2] {
            if kind == 1 && !mirrors {
                continue;
            }
            if kind == 2 {
                h.opaque_count = h.world.len() as u32;
            }
            for &m in groups {
                if kinds.get(m.polygons.indices().start) != Some(&kind) {
                    continue;
                }
                for poly in arena.polygons(m.polygons) {
                    if !poly
                        .iter()
                        .all(|v| v.pos.iter().all(|x| (*x as f32).is_finite()))
                    {
                        continue;
                    }
                    for i in 1..poly.len().saturating_sub(1) {
                        let v = [poly[0], poly[i], poly[i + 1]];
                        h.world.push(Triangle::new(
                            v.map(|v| v.pos),
                            v.map(|v| v.uv),
                            v.map(|v| v.diffuse),
                            m,
                        ));
                    }
                }
            }
        }
    }

    pub(crate) fn invalidate_image(&mut self, id: TextureId) {
        if let Some(a) = &mut self.hits.atlas
            && a.rects.contains_key(&id)
        {
            // A re-upload may change dimensions. Repack at the next view.
            self.hits.atlas = None;
            self.hits.dirty = true;
        }
    }
}

struct Atlas {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    rects: HashMap<TextureId, [u32; 2]>,
    cursor: [u32; 3],
}

impl Atlas {
    fn new(device: &wgpu::Device, side: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rt hit materials"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        Self {
            texture,
            view,
            rects: HashMap::new(),
            cursor: [0; 3],
        }
    }

    fn lookup(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        images: &HashMap<TextureId, Tex>,
        id: Option<TextureId>,
    ) -> [u32; 2] {
        let Some(id) = id else { return [0; 2] };
        if let Some(rect) = self.rects.get(&id) {
            return *rect;
        }
        let Some(src) = images.get(&id).map(|t| &t.texture) else {
            return [0; 2];
        };
        let side = self.texture.width();
        let mip = (src
            .width()
            .max(src.height())
            .next_power_of_two()
            .ilog2()
            .saturating_sub(8))
        .min(src.mip_level_count() - 1);
        let w = (src.width() >> mip).max(1);
        let h = (src.height() >> mip).max(1);
        if w > side || h > side {
            return [0; 2];
        }
        let [mut x, mut y, mut row] = self.cursor;
        if x + w > side {
            x = 0;
            y += row;
            row = 0;
        }
        if y + h > side {
            return [0; 2];
        }
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level: mip,
                ..src.as_image_copy()
            },
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d { x, y, z: 0 },
                ..self.texture.as_image_copy()
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let rect = [x | (y << 16), w | (h << 16)];
        self.rects.insert(id, rect);
        self.cursor = [x + w, y, row.max(h)];
        rect
    }

    fn record(
        &mut self,
        enc: &mut wgpu::CommandEncoder,
        images: &HashMap<TextureId, Tex>,
        t: &Triangle,
    ) -> Record {
        let mut r = t.data;
        r.rects[..2].copy_from_slice(&self.lookup(enc, images, t.texture));
        r.rects[2..].copy_from_slice(&self.lookup(enc, images, t.lightmap));
        r
    }
}

fn reserve(device: &wgpu::Device, slot: &mut Option<wgpu::Buffer>, size: usize) -> bool {
    if slot.as_ref().is_some_and(|b| b.size() >= size as u64) {
        return false;
    }
    *slot = Some(
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rt hit records"),
            size: (size as u64)
                .max(128)
                .next_power_of_two()
                .min(device.limits().max_storage_buffer_binding_size),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
    true
}

impl HitData {
    pub(super) fn invalidate_geometry(&mut self) {
        self.key = None;
        self.world.clear();
        self.opaque_count = 0;
        self.dirty = true;
    }
    pub(super) fn view(&self) -> &wgpu::TextureView {
        &self.atlas.as_ref().unwrap().view
    }
    pub(super) fn records(&self) -> &wgpu::Buffer {
        self.records.as_ref().unwrap()
    }
    pub(super) fn offsets(&self) -> &wgpu::Buffer {
        self.offsets.as_ref().unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        frame: &FrameCpu,
        scene: &SceneTarget<'_>,
        step: RayTracing,
        world: bool,
    ) {
        let mirrors = step.reflections() && self.key.is_some_and(|(_, mirrors)| mirrors);
        let world_len = if world { self.world.len() } else { 0 };
        let side = if mirrors {
            4096.min(device.limits().max_texture_dimension_2d)
        } else if world_len > 0 {
            2048.min(device.limits().max_texture_dimension_2d)
        } else {
            1
        };
        if self
            .atlas
            .as_ref()
            .is_none_or(|a| a.texture.width() != side)
        {
            self.atlas = Some(Atlas::new(device, side));
            self.dirty = true;
        }
        let atlas = self.atlas.as_mut().unwrap();
        let mut len = world_len;
        self.bases.clear();
        if world {
            self.bases.push(0);
        }
        if mirrors {
            for (_, g) in &frame.things {
                if g.indices.len() < 3 || g.positions.is_empty() {
                    continue;
                }
                self.bases.push(len as u32);
                len += g.hit_triangles.len();
            }
        }
        let n = size_of::<Record>();
        let max = device.limits().max_storage_buffer_binding_size as usize / n;
        self.dirty |= reserve(device, &mut self.records, len.min(max) * n);
        reserve(device, &mut self.offsets, self.bases.len() * 4);
        self.scratch.clear();
        if self.dirty && world {
            // Reserve the masks before less essential reflection textures.
            for t in &self.world[self.opaque_count as usize..] {
                atlas.lookup(enc, scene.textures, t.texture);
            }
            self.scratch.extend(
                self.world
                    .iter()
                    .take(max)
                    .map(|t| atlas.record(enc, scene.textures, t)),
            );
            if !self.scratch.is_empty() {
                queue.write_buffer(self.records(), 0, bytemuck::cast_slice(&self.scratch));
            }
            self.dirty = false;
        }
        if !self.bases.is_empty() {
            queue.write_buffer(self.offsets(), 0, bytemuck::cast_slice(&self.bases));
        }
        if mirrors && len > world_len && world_len < max {
            self.scratch.clear();
            let atlas = self.atlas.as_mut().unwrap();
            self.scratch.extend(
                frame
                    .things
                    .iter()
                    .flat_map(|(_, g)| &g.hit_triangles)
                    .take(max - world_len)
                    .map(|t| atlas.record(enc, scene.textures, t)),
            );
            queue.write_buffer(
                self.records(),
                (world_len * n) as u64,
                bytemuck::cast_slice(&self.scratch),
            );
        }
    }
}
