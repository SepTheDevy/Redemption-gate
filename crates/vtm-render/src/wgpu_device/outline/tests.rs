use super::*;
use crate::device::{AntiAlias, ClearFlags, RenderDevice, RgbImage};
use crate::outline::{OutlineKind, OutlineLook};
use crate::world3d::fog::SceneFog;
use crate::world3d::projection::{CameraFrame, CameraRect, Lens};
use crate::world3d::scene::WorldView;

const LOOK: OutlineLook = OutlineLook {
    width: 2.,
    colors: [0xffffff00, 0xff00ff00, 0xffffffff, 0xffff0000],
};

/// Straight along +Y from the origin.
fn view(w: u32, h: u32) -> WorldView {
    WorldView {
        rect: CameraRect::from_size(0, 0, w, h),
        lens: Lens {
            fov_deg: 90.,
            near: 1.,
            far: 4000.,
        },
        camera: CameraFrame {
            pos: [0.; 3],
            right: [1., 0., 0.],
            up: [0., 0., 1.],
            forward: [0., 1., 0.],
        },
        fog: SceneFog {
            mode: 0,
            near: 0.,
            far: 4000.,
            colour: [0; 3],
        },
        sky: None,
    }
}

/// A box from -40 to 40 in x and z, its front 400 away: a tenth of the
/// picture's width to both sides of the middle.
fn cube() -> Vec<[[f64; 3]; 4]> {
    let face = |y: f64| {
        [
            [-40., y, -40.],
            [40., y, -40.],
            [40., y, 40.],
            [-40., y, 40.],
        ]
    };
    vec![face(400.), face(440.)]
}

fn frame(w: u32, h: u32, kind: OutlineKind) -> OutlineFrame {
    let mut f = OutlineFrame::new(&view(w, h), LOOK);
    f.object(kind, 1., cube());
    f
}

/// Grey everywhere, and the world's depth as if a wall stood `wall` away.
fn device(w: u32, h: u32, wall: f32, options: DeviceOptions) -> WgpuDevice {
    let mut d = WgpuDevice::new_offscreen(w, h, options).unwrap();
    clear(&mut d, wall);
    d
}

fn clear(d: &mut WgpuDevice, wall: f32) {
    let q = view(8, 8).lens.q() as f32;
    let grey = Argb {
        a: 255,
        r: 128,
        g: 128,
        b: 128,
    };
    let all = ClearFlags {
        target: true,
        zbuffer: true,
        stencil: false,
    };
    d.clear(None, all, grey, q * (1. - 1. / wall), 0);
}

fn at(p: &RgbImage, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * p.width + x) * 3) as usize;
    [p.rgb[i], p.rgb[i + 1], p.rgb[i + 2]]
}

fn picture(d: &mut WgpuDevice, f: &OutlineFrame) -> RgbImage {
    assert!(d.draw_outlines(f));
    d.read_back_buffer().unwrap()
}

/// Red pixels of the middle row left of the box.
fn line(p: &RgbImage) -> Vec<u32> {
    let red = |&x: &u32| matches!(at(p, x, p.height / 2), [r, g, b] if r > 200 && g < 60 && b < 60);
    (0..p.width / 2).filter(red).collect()
}

#[test]
fn box_at_a_known_camera() {
    let f = frame(1000, 600, OutlineKind::Foe);
    assert_eq!(f.corners.len(), 12);
    let [l, t, r, b] = f.boxes[0];
    assert!((l - 450.).abs() <= 1. && (r - 550.).abs() <= 1., "{l} {r}");
    assert!((t - 250.).abs() <= 1. && (b - 350.).abs() <= 1., "{t} {b}");
    let [l, t, r, b] = f.region();
    assert!((444..=446).contains(&l) && (554..=556).contains(&r));
    assert!((244..=246).contains(&t) && (354..=356).contains(&b));
}

#[test]
fn what_leaves_no_mask() {
    let mut f = OutlineFrame::new(&view(1000, 600), LOOK);
    let moved = |d: [f64; 3]| {
        cube()
            .into_iter()
            .map(move |p| p.map(|c| [c[0] + d[0], c[1] + d[1], c[2]]))
    };
    f.object(OutlineKind::Foe, 0., cube());
    f.object(OutlineKind::Foe, 1., moved([2000., 0., 0.]));
    f.object(OutlineKind::Foe, 1., Vec::<[[f64; 3]; 4]>::new());
    assert!(f.is_empty() && f.corners.is_empty());
    // Around the eye it may be anywhere in the picture.
    f.object(OutlineKind::Foe, 1., moved([0., -420., 0.]));
    assert_eq!(f.region(), [-10, -10, 1010, 610]);
}

#[test]
fn no_pixel_twice() {
    let mut f = OutlineFrame::new(&view(1000, 600), LOOK);
    for x in [-300., -290., 100., 300.] {
        let one = cube()
            .into_iter()
            .map(|p| p.map(|c| [c[0] + x, c[1], c[2]]));
        f.object(OutlineKind::Thing, 1., one);
    }
    assert_eq!((f.boxes.len(), f.areas().len()), (4, 3));
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn two_real_pixels_at_every_size() {
    for (w, h) in [(1280, 720), (1920, 1080), (2560, 1600)] {
        let mut d = device(w, h, 3000., Default::default());
        let p = picture(&mut d, &frame(w, h, OutlineKind::Foe));
        let found = line(&p);
        let edge = w / 2 - w / 20;
        assert_eq!(found.len(), 2, "{w}: {found:?}");
        assert!(
            found.iter().all(|x| x.abs_diff(edge) <= 3),
            "{w}: {found:?} at {edge}"
        );
        // A dark edge outside, nothing further out and nothing inside.
        let grey = at(&p, 2, 2)[0];
        assert!(at(&p, found[0] - 1, h / 2)[0] < grey - 25);
        assert_eq!(at(&p, found[0] - 12, h / 2)[0], grey);
        assert_eq!(at(&p, w / 2, h / 2)[0], grey);
    }
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn behind_a_wall_is_quieter() {
    let (w, h) = (1280, 720);
    let strength = |wall: f32| {
        let mut d = device(w, h, wall, Default::default());
        let p = picture(&mut d, &frame(w, h, OutlineKind::Foe));
        let row = (560..600).map(|x| at(&p, x, h / 2));
        row.map(|c| i32::from(c[0]) - i32::from(c[2]))
            .max()
            .unwrap()
    };
    let (open, standing, hidden) = (strength(3000.), strength(400.), strength(200.));
    assert!(open > 240 && standing == open, "{open} {standing}");
    assert!(hidden > 70 && hidden < 150, "{hidden}");
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn nothing_without_an_object() {
    let mut d = device(640, 360, 3000., Default::default());
    let empty = OutlineFrame::new(&view(640, 360), LOOK);
    let before = d.read_back_buffer().unwrap().rgb;
    assert!(d.draw_outlines(&empty));
    assert!(matches!(d.outline, State::Unused));
    assert!(before == d.read_back_buffer().unwrap().rgb);
}

#[test]
#[ignore = "Requires a graphics adapter"]
fn the_foe_wins_and_each_kind_has_its_color() {
    let mut d = device(640, 360, 3000., Default::default());
    let mut f = frame(640, 360, OutlineKind::Foe);
    f.object(OutlineKind::Thing, 1., cube());
    assert_eq!(line(&picture(&mut d, &f)).len(), 2);
    clear(&mut d, 3000.);
    let p = picture(&mut d, &frame(640, 360, OutlineKind::Talk));
    assert!((280..292).any(|x| matches!(at(&p, x, 180), [r, g, b] if g > 200 && r < 60 && b < 60)));
}

/// With several samples and with world depth both larger and smaller than the output.
#[test]
#[ignore = "Requires a graphics adapter"]
fn every_kind_of_depth() {
    let mut d = device(640, 360, 3000., Default::default());
    d.set_anti_alias(AntiAlias::new(2));
    clear(&mut d, 3000.);
    assert!(d.msaa.is_some() && d.world_depth().1);
    assert_eq!(
        line(&picture(&mut d, &frame(640, 360, OutlineKind::Foe))).len(),
        2
    );
    let mut d = WgpuDevice::new_offscreen(640, 360, Default::default()).unwrap();
    d.set_image_quality(vtm_formats::config::ImageQuality {
        supersampling: 2,
        ..Default::default()
    });
    clear(&mut d, 3000.);
    d.begin_world_image();
    clear(&mut d, 200.);
    d.finish_world_image([0, 0, 640, 360]);
    let p = picture(&mut d, &frame(640, 360, OutlineKind::Foe));
    assert!(line(&p).is_empty(), "the large picture hides it");

    // A scaled scene also needs its own depth. A stale UI depth would hide this foe.
    d.set_image_quality(Default::default());
    d.set_world_resolution(Some((320, 180)));
    clear(&mut d, 200.);
    d.begin_world_image();
    assert_eq!(d.size(), (320, 180));
    clear(&mut d, 3000.);
    d.finish_world_image([0, 0, 640, 360]);
    let p = picture(&mut d, &frame(640, 360, OutlineKind::Foe));
    assert_eq!((p.width, p.height, line(&p).len()), (640, 360, 2));
}

/// A round body of 100 triangles a row, `wide` units across, `side` to the side.
fn body(rows: usize, wide: f64, side: f64, up: f64) -> Vec<[[f64; 3]; 4]> {
    use std::f64::consts::{PI, TAU};
    let at = |i: usize, k: usize| {
        let (turn, tall) = (i as f64 / 50. * TAU, k as f64 / rows as f64 * PI);
        let r = wide / 2. * tall.sin();
        [
            side + r * turn.cos(),
            440. + r * turn.sin(),
            up - wide * 1.4 * tall.cos(),
        ]
    };
    let quads = (0..50).flat_map(|i| (0..rows).map(move |k| (i, k)));
    quads
        .map(|(i, k)| [at(i, k), at(i + 1, k), at(i + 1, k + 1), at(i, k + 1)])
        .collect()
}

/// The whole time of 300 pictures until the card is done, so an upper limit
/// for its share. Run it alone.
#[test]
#[ignore = "Requires a graphics adapter"]
fn cost_at_2560x1600() {
    let (w, h) = (2560, 1600);
    let mut d = device(w, h, 3000., Default::default());
    let one = {
        let mut f = OutlineFrame::new(&view(w, h), LOOK);
        f.object(OutlineKind::Foe, 1., body(60, 110., 0., 0.));
        f
    };
    let many = {
        let thin = OutlineLook {
            width: 1.25,
            ..LOOK
        };
        let mut f = OutlineFrame::new(&view(w, h), thin);
        for i in 0..40 {
            let (x, y) = (f64::from(i % 8) - 3.5, f64::from(i / 8) - 2.);
            f.object(OutlineKind::Thing, 1., body(6, 16., x * 100., y * 50.));
        }
        f
    };
    for (name, f, most) in [("one figure", &one, 0.25), ("40 things", &many, 0.6)] {
        let mut best = f64::MAX;
        for _ in 0..5 {
            let start = std::time::Instant::now();
            for _ in 0..300 {
                assert!(d.draw_outlines(f));
            }
            d.read_back_buffer().unwrap();
            best = best.min(start.elapsed().as_secs_f64() * 1000. / 300.);
        }
        let b = f.boxes[0];
        println!(
            "{name}: {best:.3} ms, budget {most} ms, box {:.0}x{:.0}",
            b[2] - b[0],
            b[3] - b[1]
        );
    }
}
