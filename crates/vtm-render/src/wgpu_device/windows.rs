//! The windows of a level on the graphics card. They change only with the place.
use std::sync::Arc;

use wgpu::BindingResource as Binding;
use wgpu::util::DeviceExt;

use crate::atmosphere::Interior;
use crate::windows::{Homes, Table};

pub(super) struct Windows {
    /// `glass_panes` and `glass_cells` in windows.wgsl.
    buffers: [wgpu::Buffer; 2],
    /// The place they were made for.
    built: Option<Arc<Interior>>,
}

impl Windows {
    pub fn new(dev: &wgpu::Device) -> Self {
        Self {
            buffers: buffers(dev, &Table::new(&Homes::default(), None)),
            built: None,
        }
    }

    pub fn enter(&mut self, dev: &wgpu::Device, room: &Arc<Interior>) {
        if self.built.as_ref().is_some_and(|b| Arc::ptr_eq(b, room)) {
            return;
        }
        self.buffers = buffers(dev, &Table::new(&room.homes, room.style.windows));
        self.built = Some(room.clone());
    }

    pub fn own(&self) -> [(u32, Binding<'_>); 2] {
        let [panes, cells] = &self.buffers;
        [
            (48, panes.as_entire_binding()),
            (49, cells.as_entire_binding()),
        ]
    }
}

fn buffers(dev: &wgpu::Device, table: &Table) -> [wgpu::Buffer; 2] {
    let buffer = |label, contents| {
        dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    [
        buffer("Windows", &table.bytes()),
        buffer("Windows near a place", bytemuck::cast_slice(&table.cells)),
    ]
}
