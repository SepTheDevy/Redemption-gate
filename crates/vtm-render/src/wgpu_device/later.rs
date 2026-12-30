//! A copy of the picture that is read in a later frame, so no frame waits for
//! the graphics card. A save takes the picture beside it this way.
use super::{RgbImage, WgpuDevice};
use std::sync::mpsc::{self, TryRecvError};

/// At most one save preview may be in flight, including the pixel conversion.
pub(super) struct Waiting(mpsc::Receiver<RgbImage>);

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
        let (ready, waiting) = mpsc::channel();
        let mapped = buffer.clone();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if result.is_err() {
                    return;
                }
                // Map callbacks can run inside poll on the render thread. Packing a Retina
                // image into RGB there takes longer than a frame. Keep the mapping alive
                // until the worker has copied the last row, excluding GPU padding.
                let _ = std::thread::Builder::new()
                    .name("Gate save preview".into())
                    .spawn(move || {
                        let Ok(data) = mapped.slice(..).get_mapped_range() else {
                            return;
                        };
                        let mut rgb = vec![0; width as usize * height as usize * 3];
                        for (line, dst) in data
                            .chunks_exact(row as usize)
                            .zip(rgb.chunks_exact_mut(width as usize * 3))
                        {
                            for (pixel, out) in line.chunks_exact(4).zip(dst.chunks_exact_mut(3)) {
                                out.copy_from_slice(&pixel[..3]);
                            }
                        }
                        drop(data);
                        mapped.unmap();
                        let _ = ready.send(RgbImage { width, height, rgb });
                    });
            });
        self.later = Some(Waiting(waiting));
        true
    }

    /// Return at once, including while the preview is being packed.
    pub(super) fn copied(&mut self) -> Option<RgbImage> {
        let waiting = self.later.as_ref()?;
        let _ = self.device.poll(wgpu::PollType::Poll);
        let result = match waiting.0.try_recv() {
            Ok(image) => Some(image),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.later = None;
        result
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
