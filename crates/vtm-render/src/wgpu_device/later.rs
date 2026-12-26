//! A copy of the picture that is read in a later frame, so no frame waits for
//! the graphics card. A save takes the picture beside it this way.
use super::{RgbImage, WgpuDevice};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const ON_ITS_WAY: u8 = 0;
const THERE: u8 = 1;
const LOST: u8 = 2;

/// A copy the card still works on.
pub(super) struct Waiting {
    buffer: wgpu::Buffer,
    row: u32,
    size: (u32, u32),
    state: Arc<AtomicU8>,
}

impl WgpuDevice {
    /// Orders a copy of the back buffer. False while one is on its way.
    pub(super) fn copy_later(&mut self) -> bool {
        if self.later.is_some() || self.width == 0 || self.height == 0 {
            return false;
        }
        self.flush_all();
        let (width, height) = (self.width, self.height);
        let row = (width * 4).div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture read later"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.submit(enc);
        let state = Arc::new(AtomicU8::new(ON_ITS_WAY));
        let told = state.clone();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            told.store(if r.is_ok() { THERE } else { LOST }, Ordering::Release);
        });
        self.later = Some(Waiting {
            buffer,
            row,
            size: (width, height),
            state,
        });
        true
    }

    /// The ordered copy once it has arrived. Returns at once.
    pub(super) fn copied(&mut self) -> Option<RgbImage> {
        let waiting = self.later.as_ref()?;
        // Looks what the card has finished, without waiting for more.
        let _ = self.device.poll(wgpu::PollType::Poll);
        match waiting.state.load(Ordering::Acquire) {
            ON_ITS_WAY => return None,
            THERE => {}
            _ => {
                self.later = None;
                return None;
            }
        }
        let Waiting {
            buffer,
            row,
            size: (width, height),
            ..
        } = self.later.take()?;
        let data = buffer.slice(..).get_mapped_range().ok()?;
        let mut rgb = Vec::with_capacity((width * height * 3) as usize);
        for line in data.chunks_exact(row as usize) {
            for pixel in line[..(width * 4) as usize].chunks_exact(4) {
                rgb.extend_from_slice(&pixel[..3]);
            }
        }
        drop(data);
        buffer.unmap();
        Some(RgbImage { width, height, rgb })
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn the_ordered_copy_arrives_in_a_later_frame() {
    use crate::device::{Argb, ClearFlags, RenderDevice};
    let mut d = WgpuDevice::new_offscreen(130, 3, Default::default()).unwrap();
    let flags = ClearFlags {
        target: true,
        zbuffer: false,
        stencil: false,
    };
    let colour = Argb {
        a: 255,
        r: 0x10,
        g: 0x20,
        b: 0x30,
    };
    d.clear(None, flags, colour, 1., 0);
    assert!(d.ask_scene());
    assert!(!d.ask_scene(), "one copy at a time");
    let picture = (0..2000).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(1));
        d.take_scene()
    });
    let picture = picture.expect("the copy arrives");
    assert_eq!((picture.width, picture.height), (130, 3));
    assert_eq!(picture.rgb.len(), 130 * 3 * 3);
    assert!(picture.rgb.chunks_exact(3).all(|p| p == [0x10, 0x20, 0x30]));
    assert!(d.take_scene().is_none() && d.ask_scene());
}
