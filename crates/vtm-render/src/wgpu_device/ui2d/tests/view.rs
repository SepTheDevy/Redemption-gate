//! 3D views in a target, and parts of a sheet as the card reads them.
use super::*;
use crate::device::{AntiAlias, Rect, TextureDesc, TextureId};
use crate::ui2d::tests::edges::{green_parts, three_parts};
use crate::world3d::arena::FrameArena;
use crate::world3d::census::Class;
use crate::world3d::fog::SceneFog;
use crate::world3d::projection::{CameraFrame, CameraRect, Lens};
use crate::world3d::scene::{SceneDraw, SceneScratch, WorldVertex, WorldView, render_panel_view};

/// A near green square and a red one behind it, drawn later, over the whole output.
fn squares(d: &mut WgpuDevice, layer: Layer) {
    let id: TextureId = 77;
    let desc = TextureDesc {
        width: 1,
        height: 1,
        levels: 1,
        format: TexelFormat::A8R8G8B8,
    };
    d.create_texture(id, desc).unwrap();
    let one = Rect {
        w: 1,
        h: 1,
        ..Default::default()
    };
    d.upload_texture(id, 0, one, &[255; 4]).unwrap();
    let mut arena = FrameArena::default();
    let mut square = |x: f64, z: f64, half: f64, diffuse: u32| {
        let corners = [(-1., -1.), (-1., 1.), (1., 1.), (1., -1.)];
        let polygon = corners.map(|(i, j)| WorldVertex {
            pos: [x + i * half, j * half, z],
            diffuse,
            uv: [[0.5; 2]; 2],
        });
        let list = arena.push_polygons(&[polygon.to_vec()]);
        SceneDraw::new(Class::PanelModel, "rgb2sided", [Some(id), None], list)
    };
    let draws = [
        square(0., 4., 1., 0xff00_ff00),
        square(1., 8., 3., 0xffff_0000),
    ];
    let (w, h) = d.size();
    let view = WorldView {
        rect: CameraRect {
            x0: 0.,
            y0: 0.,
            x1: w as f32,
            y1: h as f32,
        },
        lens: Lens {
            fov_deg: 60.,
            near: 1.,
            far: 100.,
        },
        camera: CameraFrame {
            pos: [0.; 3],
            right: [1., 0., 0.],
            up: [0., 1., 0.],
            forward: [0., 0., 1.],
        },
        fog: SceneFog {
            mode: 0,
            near: 0.,
            far: 0.,
            colour: [0; 3],
        },
        sky: None,
    };
    let clear = Some(Argb::new(255, 9, 8, 70));
    let mut scratch = SceneScratch::default();
    d.set_layer(layer);
    render_panel_view(d, &view, clear, &arena, &draws, &mut scratch).unwrap();
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn a_3d_view_in_a_target_is_the_one_on_the_screen() {
    let mut own = device(48, 32);
    squares(&mut own, Layer::Ui);
    let wanted = own.read_back_buffer().unwrap().rgb;
    let at = |x: usize, y: usize| wanted[(y * 48 + x) * 3..][..3].to_vec();
    assert_eq!(
        at(24, 16),
        [0, 255, 0],
        "the near square covers the far one"
    );
    assert_eq!((at(40, 16), at(1, 1)), (vec![255, 0, 0], vec![9, 8, 70]));
    let mut t = UiTextures::new();
    let live = t.target(48, 32).unwrap();
    for aa in [0, 2] {
        let mut d = device(100, 60);
        d.set_anti_alias(AntiAlias::new(aa));
        cleared(&mut d, Layer::Scene, [1, 2, 3]);
        let shown = checked(&mut d, |d| {
            assert!(d.begin_ui_target(live, &t, 0));
            squares(d, Layer::Ui);
            // A picture taken here must not change those taken later.
            assert_eq!(d.read_gamma_view().unwrap().width, 48);
            d.end_ui_target();
            assert_eq!(d.read_gamma_view().unwrap().width, 100);
            let mut f = UiFrame::new();
            f.begin((100, 60));
            f.image(live.opaque(), [20., 10., 48., 32.], WHITE);
            d.draw_ui(&f, &t);
            d.read_back_buffer().unwrap().rgb
        });
        for y in 0..32 {
            let (from, to) = (((y + 10) * 100 + 20) * 3, y * 48 * 3);
            assert_eq!(shown[from..from + 144], wanted[to..to + 144], "row {y}");
        }
        assert_eq!(shown[..3], [1, 2, 3]);
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn parts_of_a_sheet_are_cut_as_by_the_painter() {
    let mut t = UiTextures::new();
    let a = three_parts(&mut t);
    let mut d = device(40, 64);
    let mut f = UiFrame::new();
    for step in 0..40 {
        f.begin((40, 64));
        green_parts(&mut f, a, step);
        cleared(&mut d, Layer::Ui, [0; 3]);
        let card = drawn(&mut d, &f, &t);
        for p in card.rgb.chunks_exact(3) {
            assert_eq!((p[0], p[2]), (0, 0), "a neighbour shows");
        }
        let off = differences(&card, &f, &t, 0xff00_0000);
        assert!(off.iter().filter(|&&v| v > 2).count() <= 2, "step {step}");
    }
}

/// Three frames of a world under DLSS, with or without a target drawn between the world and the interface.
fn dlss_frames(d: &mut WgpuDevice, target: bool) -> Vec<RgbImage> {
    let mut t = UiTextures::new();
    let live = t.target(48, 32).unwrap();
    let mut f = UiFrame::new();
    let frames = 0..3;
    let frames = frames.map(|_| {
        cleared(d, Layer::Scene, [0; 3]);
        squares(d, Layer::Scene);
        let shown = checked(d, |d| {
            f.begin(d.size());
            if target {
                assert!(d.begin_ui_target(live, &t, 0));
                squares(d, Layer::Ui);
                d.end_ui_target();
                f.image(live.opaque(), [20., 10., 48., 32.], WHITE);
            }
            f.rect([300., 200., 10., 10.], WHITE);
            d.draw_ui(&f, &t);
            d.read_back_buffer().unwrap()
        });
        d.present().unwrap();
        shown
    });
    frames.collect()
}

/// Only a build with the DLSS SDK on a card that has it checks something here.
#[test]
#[ignore = "Requires a graphics adapter"]
fn a_target_leaves_dlss_as_it_was() {
    let [with, without] = [true, false].map(|target| {
        let options = crate::device::DeviceOptions {
            dlss: true,
            ..Default::default()
        };
        let mut d = WgpuDevice::new_offscreen(640, 360, options).unwrap();
        let input = d.set_dlss(crate::device::Dlss { step: 1 });
        if input.is_none() {
            println!("no DLSS here: {:?}", d.dlss_unavailable_reason());
        }
        let shown = input.map(|_| dlss_frames(&mut d, target));
        assert_eq!((d.dlss_input_size(), d.size()), (input, (640, 360)));
        shown
    });
    let (Some(with), Some(without)) = (with, without) else {
        return;
    };
    for (turn, (a, b)) in with.iter().zip(&without).enumerate() {
        let at = |p: &RgbImage, x: usize, y: usize| [0, 1, 2].map(|k| p.rgb[(y * 640 + x) * 3 + k]);
        assert_eq!((at(a, 44, 26), at(a, 60, 26)), ([0, 255, 0], [255, 0, 0]));
        assert_eq!(at(a, 300, 205), [255; 3]);
        assert_eq!(at(b, 320, 180), [0, 255, 0], "the world in turn {turn}");
        for y in 0..360 {
            for x in (0..640).filter(|x| !(20..68).contains(x) || !(10..42).contains(&y)) {
                assert_eq!(at(a, x, y), at(b, x, y), "{x} {y} in turn {turn}");
            }
        }
    }
}

/// More corners than 16 bits can number: one square per pixel, the last ones as right as the first.
#[test]
#[ignore = "Requires a graphics adapter"]
fn a_list_may_have_very_many_corners() {
    let mut d = device(200, 200);
    let mut f = UiFrame::new();
    f.begin(d.size());
    let colour = |x: u32, y: u32| 0xff00_0000 | x << 16 | y << 8 | (x ^ y) & 0xff;
    for (x, y) in (0..200 * 200).map(|i| (i % 200, i / 200)) {
        f.rect([x as f32, y as f32, 1., 1.], colour(x, y));
    }
    assert!(f.corners().len() > 100_000);
    cleared(&mut d, Layer::Ui, [0; 3]);
    let card = drawn(&mut d, &f, &UiTextures::new());
    for (i, p) in card.rgb.chunks_exact(3).enumerate() {
        let c = colour(i as u32 % 200, i as u32 / 200).to_be_bytes();
        assert_eq!(p, &c[1..], "square {i}");
    }
}
