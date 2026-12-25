use std::collections::HashMap;

use super::*;
use crate::device::{Argb, ClearFlags, RenderDevice, RgbImage, TexelFormat};
use crate::r2d::frame::{DrawList, UiRenderer};
use crate::r2d::image::UiImage;
use crate::r2d::quad::UiQuad;
use crate::ui2d::soft::Picture;
use crate::ui2d::tests::{everything, sheet};
use crate::ui2d::{Area, premultiply};

mod view;

const WHITE: u32 = 0xffff_ffff;
const ALL: ClearFlags = ClearFlags {
    target: true,
    zbuffer: true,
    stencil: false,
};

fn device(w: u32, h: u32) -> WgpuDevice {
    WgpuDevice::new_offscreen(w, h, Default::default()).unwrap()
}

fn cleared(d: &mut WgpuDevice, layer: Layer, [r, g, b]: [u8; 3]) {
    d.set_layer(layer);
    d.clear(None, ALL, Argb::new(255, r, g, b), 1., 0);
}

/// Runs `f` and fails with the first complaint of the graphics interface.
fn checked<T>(d: &mut WgpuDevice, f: impl FnOnce(&mut WgpuDevice) -> T) -> T {
    let scope = d.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let out = f(d);
    if let Some(e) = super::super::block_on(scope.pop()) {
        panic!("{e}");
    }
    out
}

fn drawn(d: &mut WgpuDevice, f: &UiFrame, t: &UiTextures) -> RgbImage {
    checked(d, |d| {
        assert!(d.draw_ui(f, t));
        d.read_back_buffer().unwrap()
    })
}

/// The largest difference of each pixel between the card and the painter over the same background.
fn differences(card: &RgbImage, f: &UiFrame, t: &UiTextures, argb: u32) -> Vec<u8> {
    let mut p = Picture::filled(card.width, card.height, argb);
    p.paint(f, t);
    let pixel = |(a, b): (&[u8], &[u8])| (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap();
    let pairs = card.rgb.chunks_exact(3).zip(p.rgba.chunks_exact(4));
    pairs.map(pixel).collect()
}

fn sheets() -> (UiTextures, UiTexture, UiTexture) {
    let mut t = UiTextures::new();
    let soft: Vec<u32> = (0..32 * 32)
        .map(|i| (i % 32 * 8) << 24 | (i / 32 * 8) << 16 | 0xff << 8 | 90)
        .collect();
    let a = t.create(16, 12, sheet(16, 12)).unwrap();
    let b = t.create(32, 32, premultiply(&soft)).unwrap();
    (t, a, b)
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn card_and_painter_agree() {
    let (t, a, b) = sheets();
    let mut d = device(200, 200);
    // Hard edges: every pixel within 2 of 255.
    let mut f = UiFrame::new();
    f.begin((200, 200));
    f.tile(b, [0., 0., 200., 200.], [3., 7.], 1., WHITE);
    f.image(a, [20., 20., 16., 12.], 0xc0ff_ffff);
    f.sprite(a, [2., 2., 8., 8.], [50., 20., 37., 29.], WHITE);
    f.nine(
        a,
        a.whole(),
        [4., 4., 4., 4.],
        [20., 60., 90., 70.],
        2.,
        WHITE,
    );
    f.gradient(
        [120., 20., 60., 60.],
        [0xffff_0000, 0x8000_ff00, 0xff00_00ff, 0x20ff_ffff],
    );
    f.rect([130.4, 100.3, 40.3, 50.6], 0x90a0_b0c0);
    cleared(&mut d, Layer::Ui, [40, 50, 60]);
    let hard = differences(&drawn(&mut d, &f, &t), &f, &t, 0xff28_323c);
    println!("hard shapes: at most {:?}", hard.iter().max());
    assert!(hard.iter().all(|&v| v <= 2));
    // Everything together: soft edges may differ a little more, and only a few do.
    f.begin((200, 200));
    everything(&mut f, a, b);
    cleared(&mut d, Layer::Ui, [40, 50, 60]);
    let soft = differences(&drawn(&mut d, &f, &t), &f, &t, 0xff28_323c);
    let more = soft.iter().filter(|&&v| v > 2).count();
    println!(
        "all shapes: at most {:?}, {more} pixels of 40000 above 2",
        soft.iter().max()
    );
    assert!(soft.iter().all(|&v| v <= 8) && more < 40);
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn colours_are_those_of_the_interface_rectangle() {
    let (w, h) = (640, 480);
    let argb: Vec<u32> = (0..w * h)
        .map(|i| (i % 256) << 24 | (i / w % 256) << 16 | (i * 3 % 256) << 8 | (255 - i % 256))
        .collect();
    let mut image = UiImage::new(TexelFormat::A8R8G8B8, w, h);
    // Its rows run from the bottom.
    let rows = argb.chunks_exact(w as usize).rev().flatten();
    image.data = rows.flat_map(|p| p.to_le_bytes()).collect();
    let images = HashMap::from([(1, crate::r2d::frame::UiTexture::single(image))]);
    let quad = UiQuad::layout(1, 0., 0., 640, 480, (640, 480), 255).unwrap();
    let list = DrawList {
        icons: vec![quad],
        ..Default::default()
    };
    let mut d = device(w, h);
    let mut ramp = crate::device::GammaRamp::identity();
    ramp.green = std::array::from_fn(|i| ((i as f32 / 255.).powf(0.7) * 65535.) as u16);
    d.set_gamma_ramp(&ramp);
    let shots = |d: &mut WgpuDevice| {
        [
            d.read_back_buffer().unwrap().rgb,
            d.read_gamma_view().unwrap().rgb,
        ]
    };
    cleared(&mut d, Layer::Ui, [90, 60, 30]);
    UiRenderer::new(1).render(&mut d, &list, &images).unwrap();
    let old = shots(&mut d);
    let mut t = UiTextures::new();
    let a = t.create(w, h, premultiply(&argb)).unwrap();
    let mut f = UiFrame::new();
    f.begin((w, h));
    f.image(a, a.whole(), WHITE);
    cleared(&mut d, Layer::Ui, [90, 60, 30]);
    d.draw_ui(&f, &t);
    let new = shots(&mut d);
    let most = old[0]
        .iter()
        .zip(&new[0])
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    println!("against the interface rectangle: at most {most:?}");
    assert!(most <= Some(1));
    // The gamma ramp acts on both in the same way.
    for [plain, shown] in [&old, &new] {
        let ramped = plain.iter().enumerate().map(|(i, &v)| ramp.view(i % 3, v));
        assert!(ramped.eq(shown.iter().copied()));
        assert_ne!(plain, shown);
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn only_changes_travel_and_the_picture_is_right() {
    let (mut t, a, b) = sheets();
    let mut d = device(200, 200);
    let mut f = UiFrame::new();
    let mut step = |d: &mut WgpuDevice, t: &UiTextures, x: f32| {
        f.begin((200, 200));
        f.rect([0., 0., 200., 200.], 0xff20_2020);
        for i in 0..400 {
            f.rect(
                [(i % 20) as f32 * 10., (i / 20) as f32 * 10., 5., 5.],
                WHITE,
            );
        }
        f.image(a, [x, 100., 16., 12.], WHITE);
        f.image(b, [x, 150., 32., 32.], WHITE);
        let card = drawn(d, &f, t);
        assert!(
            differences(&card, &f, t, 0xff00_0000)
                .iter()
                .all(|&v| v <= 2)
        );
    };
    step(&mut d, &t, 10.);
    step(&mut d, &t, 10.);
    step(&mut d, &t, 50.);
    t.write(a, [3, 2, 5, 4], &[200; 80]).unwrap();
    t.write(b, [0, 0, 7, 9], &[90; 252]).unwrap();
    step(&mut d, &t, 50.);
    let bytes = |d: &WgpuDevice| d.ui.as_ref().unwrap().lists[0].corners.held.clone();
    assert_eq!(bytes(&d).len(), 403 * 4 * 32);
    // A new size of the output and a new device need nothing from the caller.
    d.resize(160, 220).unwrap();
    f.begin((160, 220));
    everything(&mut f, a, b);
    let card = drawn(&mut d, &f, &t);
    let off = differences(&card, &f, &t, 0xff00_0000);
    assert!(off.iter().filter(|&&v| v > 2).count() < 40);
    let mut other = device(160, 220);
    assert_eq!(drawn(&mut other, &f, &t).rgb, card.rgb);
    // Textures go with their store.
    assert_eq!(d.ui.as_ref().unwrap().textures.len(), 2);
    drop(t);
    drawn(&mut d, &f, &UiTextures::new());
    assert_eq!(d.ui.as_ref().unwrap().textures.len(), 0);
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn the_world_with_anti_aliasing_does_not_swallow_the_list() {
    let mut d = device(64, 64);
    let samples = d.set_anti_alias(crate::device::AntiAlias::new(2));
    assert!(samples > 1);
    let t = UiTextures::new();
    let mut f = UiFrame::new();
    f.begin((64, 64));
    f.rect([10., 10., 20., 20.], 0xff00_ff00);
    cleared(&mut d, Layer::Scene, [200, 0, 0]);
    let p = drawn(&mut d, &f, &t);
    let at = |p: &RgbImage, x: usize, y: usize| p.rgb[(y * 64 + x) * 3..][..3].to_vec();
    assert_eq!(
        (at(&p, 15, 15), at(&p, 5, 5)),
        (vec![0, 255, 0], vec![200, 0, 0])
    );
    // World pictures drawn after a list start from it.
    d.set_layer(Layer::Scene);
    let part = [[0, 0, 12, 64]];
    d.clear(Some(&part), ALL, Argb::new(255, 0, 0, 200), 1., 0);
    let p = d.read_back_buffer().unwrap();
    assert_eq!(
        (at(&p, 15, 15), at(&p, 11, 15)),
        (vec![0, 255, 0], vec![0, 0, 200])
    );
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn a_target_is_drawn_and_used_without_reading_back() {
    let (mut t, a, b) = sheets();
    let live = t.target(48, 32).unwrap();
    for aa in [0, 2] {
        let mut d = device(200, 100);
        d.set_anti_alias(crate::device::AntiAlias::new(aa));
        cleared(&mut d, Layer::Scene, [10, 20, 30]);
        d.set_viewport(Viewport {
            w: 111,
            ..d.state.viewport
        });
        assert!(!d.ui_target_ready(live));
        assert!(!d.begin_ui_target(a, &t, 0), "a sheet is no target");
        let mut inner = UiFrame::new();
        inner.begin((48, 32));
        inner.rect([4., 4., 40., 24.], 0x8000_ff00);
        // A picture inside itself would be an error of the graphics interface.
        inner.image(live, [0., 0., 4., 4.], WHITE);
        checked(&mut d, |d| {
            assert!(d.begin_ui_target(live, &t, 0));
            assert!(!d.begin_ui_target(live, &t, 0), "one at a time");
            assert_eq!(d.size(), (48, 32));
            let viewport = d.state.viewport;
            assert_eq!((viewport.w, viewport.h), (48, 32));
            d.draw_ui(&inner, &t);
            d.end_ui_target();
            d.end_ui_target();
        });
        assert_eq!((d.size(), d.state.viewport.w), ((200, 100), 111));
        assert_eq!((d.layer, d.msaa.is_some()), (Layer::Scene, aa > 0));
        assert!(d.ui_target_ready(live));
        let mut f = UiFrame::new();
        f.begin((200, 100));
        f.image(live, [10., 10., 48., 32.], WHITE);
        f.image(live.opaque(), [70., 10., 48., 32.], WHITE);
        f.image(b, [130., 10., 32., 32.], WHITE);
        let p = drawn(&mut d, &f, &t);
        let at = |x: usize, y: usize| p.rgb[(y * 200 + x) * 3..][..3].to_vec();
        assert_eq!(at(5, 5), [10, 20, 30]);
        assert_eq!(at(11, 11), [10, 20, 30], "stays transparent");
        assert_eq!(at(30, 20), [5, 138, 15]);
        assert_eq!((at(71, 11), at(90, 20)), (vec![0; 3], vec![0, 128, 0]));
        // The painter of the menus and the 3D views goes into it as well.
        let image = UiImage::filled(TexelFormat::A8R8G8B8, 64, 64, 0xff30_60c0);
        let images = HashMap::from([(1, crate::r2d::frame::UiTexture::single(image))]);
        let list = DrawList {
            icons: vec![UiQuad::layout(1, 0., 0., 640, 480, (64, 64), 255).unwrap()],
            ..Default::default()
        };
        checked(&mut d, |d| {
            assert!(d.begin_ui_target(live, &t, WHITE));
            UiRenderer::new(1).render(d, &list, &images).unwrap();
            d.end_ui_target();
        });
        let p = drawn(&mut d, &f, &t);
        assert_eq!(p.rgb[(20 * 200 + 90) * 3..][..3], [0x30, 0x60, 0xc0]);
        assert_eq!(p.rgb[(60 * 200 + 90) * 3..][..3], [10, 20, 30]);
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn a_new_size_or_a_present_closes_a_forgotten_target() {
    let mut t = UiTextures::new();
    let live = t.target(32, 32).unwrap();
    let mut d = device(64, 64);
    assert!(d.begin_ui_target(live, &t, WHITE));
    d.present().unwrap();
    assert_eq!(d.size(), (64, 64));
    assert!(d.begin_ui_target(live, &t, WHITE));
    d.resize(80, 70).unwrap();
    assert_eq!(d.size(), (80, 70));
    assert!(d.ui_target_ready(live));
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn clips_beyond_a_smaller_output_do_no_harm() {
    let t = UiTextures::new();
    let mut d = device(50, 40);
    let mut f = UiFrame::new();
    f.begin((100, 100));
    let all: Area = [0., 0., 100., 100.];
    f.push_clip([60., 60., 30., 30.]);
    f.rect(all, WHITE);
    f.pop_clip();
    f.push_clip([20., 20., 60., 60.]);
    f.rect(all, 0xff00_00ff);
    f.pop_clip();
    cleared(&mut d, Layer::Ui, [0; 3]);
    let p = drawn(&mut d, &f, &t);
    let blue = p.rgb.chunks_exact(3).filter(|p| p[2] == 255).count();
    assert_eq!(blue, 30 * 20);
}
