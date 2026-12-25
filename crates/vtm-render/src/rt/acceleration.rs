//! Scene geometry uploads and acceleration structure builds.

use super::*;

pub(super) struct WorldAs {
    pub(super) id: u64,
    blas: wgpu::Blas,
    /// Kept alive while the structure is (its build reads it).
    _indices: wgpu::Buffer,
    origin: [f64; 3],
    /// Whether the structure holds triangles (an empty one is not an instance).
    pub(super) any: bool,
}

mod rigid;
pub(super) use rigid::MeshCache;

impl RtGpu {
    fn grow(device: &wgpu::Device, slot: &mut Option<(wgpu::Buffer, u64)>, label: &str, need: u64) {
        if slot.as_ref().is_some_and(|(_, cap)| *cap >= need) {
            return;
        }
        let cap = need.max(4096).next_power_of_two();
        *slot = Some((
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: cap,
                usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            cap,
        ));
    }

    pub(super) fn build_scene(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        frame: &FrameCpu,
        world: Option<WorldSource<'_>>,
    ) {
        // The level's bottom-level structure, once per geometry (and kinds).
        let mut world_index_buf = None;
        if let Some(w) = &world
            && self.world.as_ref().is_none_or(|have| have.id != w.id)
        {
            let kinds = self
                .kinds
                .as_ref()
                .filter(|(id, k)| *id == w.id && k.len() + 1 == w.first.len())
                .map(|(_, k)| k.as_slice());
            // The opaque range always precedes the cutouts. Keep geometry and
            // primitive order identical to the material records in hits.rs.
            let mut idx = world_indices(w.first, w.indices, kinds);
            let opaque = idx.len() as u32;
            if let Some(kinds) = kinds {
                for (i, &kind) in kinds.iter().enumerate() {
                    if kind == 2 {
                        idx.extend_from_slice(
                            &w.indices[w.first[i] as usize..w.first[i + 1] as usize],
                        );
                    }
                }
            }
            let ibuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rt world indices"),
                size: ((idx.len() * 4) as u64).max(16),
                usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            if !idx.is_empty() {
                queue.write_buffer(&ibuf, 0, bytemuck::cast_slice(&idx));
            }
            let mut sizes = Vec::new();
            for (count, flags) in [
                (opaque, wgpu::AccelerationStructureGeometryFlags::OPAQUE),
                (
                    idx.len() as u32 - opaque,
                    wgpu::AccelerationStructureGeometryFlags::empty(),
                ),
            ] {
                if count > 0 {
                    sizes.push(wgpu::BlasTriangleGeometrySizeDescriptor {
                        vertex_format: wgpu::VertexFormat::Float32x3,
                        vertex_count: w.vertex_count.max(1),
                        index_format: Some(wgpu::IndexFormat::Uint32),
                        index_count: Some(count),
                        flags,
                    });
                }
            }
            if sizes.is_empty() {
                sizes.push(wgpu::BlasTriangleGeometrySizeDescriptor {
                    vertex_format: wgpu::VertexFormat::Float32x3,
                    vertex_count: w.vertex_count.max(1),
                    index_format: Some(wgpu::IndexFormat::Uint32),
                    index_count: Some(3),
                    flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
                });
            }
            let blas = device.create_blas(
                &wgpu::CreateBlasDescriptor {
                    label: Some("rt world"),
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                },
                wgpu::BlasGeometrySizeDescriptors::Triangles {
                    descriptors: sizes.clone(),
                },
            );
            world_index_buf = Some((sizes, opaque));
            self.world = Some(WorldAs {
                id: w.id,
                blas,
                _indices: ibuf,
                origin: w.origin,
                any: idx.len() >= 3 && w.vertex_count > 0,
            });
        }
        let instances = self.things.plan(frame);
        let mut spans = Vec::new();
        let (mut vertex_count, mut index_count) = (0u32, 0u32);
        for &instance in instances.iter().filter(|i| i.build) {
            let mesh = self.things.mesh(instance);
            let nv = mesh.positions.len() as u32;
            let ni = (mesh.indices.len() / 3 * 3) as u32;
            let size = wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: nv,
                index_format: Some(wgpu::IndexFormat::Uint32),
                index_count: Some(ni),
                flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
            };
            self.things.allocate(instance, || {
                device.create_blas(
                    &wgpu::CreateBlasDescriptor {
                        label: Some("rt thing"),
                        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD,
                        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                    },
                    wgpu::BlasGeometrySizeDescriptors::Triangles {
                        descriptors: vec![size.clone()],
                    },
                )
            });
            spans.push((instance, vertex_count, index_count, size));
            vertex_count += nv;
            index_count += ni;
        }
        // Pack only changed geometry directly into the queue's two staging areas.
        if !spans.is_empty() {
            let pos_bytes = u64::from(vertex_count) * 12;
            let idx_bytes = u64::from(index_count) * 4;
            Self::grow(device, &mut self.thing_pos, "rt thing positions", pos_bytes);
            Self::grow(device, &mut self.thing_idx, "rt thing indices", idx_bytes);
            let pb = &self.thing_pos.as_ref().unwrap().0;
            let ib = &self.thing_idx.as_ref().unwrap().0;
            let mut pos = queue.write_buffer_with(pb, 0, wgpu::BufferSize::new(pos_bytes).unwrap());
            let mut idx = queue.write_buffer_with(ib, 0, wgpu::BufferSize::new(idx_bytes).unwrap());
            for &(instance, v0, i0, _) in &spans {
                let mesh = self.things.mesh(instance);
                for (staging, buffer, offset, bytes) in [
                    (
                        &mut pos,
                        pb,
                        v0 as usize * 12,
                        bytemuck::cast_slice::<_, u8>(&mesh.positions),
                    ),
                    (
                        &mut idx,
                        ib,
                        i0 as usize * 4,
                        bytemuck::cast_slice(&mesh.indices[..mesh.indices.len() / 3 * 3]),
                    ),
                ] {
                    if let Some(view) = staging {
                        view.slice(offset..offset + bytes.len())
                            .copy_from_slice(bytes);
                    } else {
                        queue.write_buffer(buffer, offset as u64, bytes);
                    }
                }
            }
        }
        // The top level: the world and every thing drawn this frame.
        let want = 1 + instances.len() as u32;
        if self.tlas.as_ref().is_none_or(|(_, cap)| *cap < want) {
            let cap = want.next_power_of_two().max(64);
            let tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
                label: Some("rt scene"),
                max_instances: cap,
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            });
            self.tlas = Some((tlas, cap));
        }
        let Some((tlas, cap)) = self.tlas.as_mut() else {
            return;
        };
        let mut slot = 0usize;
        if let Some(w) = self.world.as_ref().filter(|w| w.any) {
            let t: [f32; 3] = std::array::from_fn(|k| (w.origin[k] - frame.eye[k]) as f32);
            tlas[slot] = Some(wgpu::TlasInstance::new(
                &w.blas,
                [
                    1.0, 0.0, 0.0, t[0], 0.0, 1.0, 0.0, t[1], 0.0, 0.0, 1.0, t[2],
                ],
                0,
                MASK_WORLD,
                0,
                wgpu::AccelerationStructureInstanceFlags::empty(),
            ));
            slot += 1;
        }
        let carrier = frame.light_carrier();
        for &instance in &instances {
            tlas[slot] = Some(wgpu::TlasInstance::new(
                self.things.mesh(instance).blas.as_ref().unwrap(),
                instance.transform,
                instance.id & 0x00ff_ffff,
                if carrier == Some(instance.id) {
                    MASK_CARRIER
                } else {
                    MASK_THINGS
                },
                0,
                wgpu::AccelerationStructureInstanceFlags::empty(),
            ));
            slot += 1;
        }
        for k in slot..*cap as usize {
            tlas[k] = None;
        }
        {
            let world_entry = match (&world, &world_index_buf, &self.world) {
                (Some(w), Some((parts, opaque)), Some(wa)) if wa.any => {
                    Some(wgpu::BlasBuildEntry {
                        blas: &wa.blas,
                        geometry: wgpu::BlasGeometries::TriangleGeometries(
                            parts
                                .iter()
                                .enumerate()
                                .map(|(i, size)| wgpu::BlasTriangleGeometry {
                                    size,
                                    vertex_buffer: w.positions,
                                    first_vertex: 0,
                                    vertex_stride: 12,
                                    index_buffer: Some(&wa._indices),
                                    first_index: Some(if i == 0 { 0 } else { *opaque }),
                                    transform_buffer: None,
                                    transform_buffer_offset: None,
                                })
                                .collect(),
                        ),
                    })
                }
                _ => None,
            };
            let mut entries: Vec<wgpu::BlasBuildEntry<'_>> = world_entry.into_iter().collect();
            if let (Some((pb, _)), Some((ib, _))) = (&self.thing_pos, &self.thing_idx) {
                for &(instance, v0, i0, ref size) in &spans {
                    entries.push(wgpu::BlasBuildEntry {
                        blas: self.things.mesh(instance).blas.as_ref().unwrap(),
                        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                            wgpu::BlasTriangleGeometry {
                                size,
                                vertex_buffer: pb,
                                first_vertex: v0,
                                vertex_stride: 12,
                                index_buffer: Some(ib),
                                first_index: Some(i0),
                                transform_buffer: None,
                                transform_buffer_offset: None,
                            },
                        ]),
                    });
                }
            }
            enc.build_acceleration_structures(entries.iter(), std::iter::once(&*tlas));
        }
        self.things.finish();
    }
}
