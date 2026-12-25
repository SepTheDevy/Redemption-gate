use std::f32::consts::{PI, TAU};

use super::soft::{NO_PIXELS, Picture};
use super::*;

pub(crate) mod edges;

const WHITE: u32 = 0xffff_ffff;

/// A sheet of `w` x `h` where every pixel has its own colour.
pub(crate) fn sheet(w: u32, h: u32) -> Vec<u8> {
    let argb: Vec<u32> = (0..w * h)
        .map(|i| 0xff00_0000 | (i % w * 40 % 256) << 16 | (i / w * 24 % 256) << 8 | (i * 7 % 256))
        .collect();
    premultiply(&argb)
}

fn frame(w: u32, h: u32) -> UiFrame {
    let mut f = UiFrame::new();
    f.begin((w, h));
    f
}

fn painted(f: &UiFrame, t: &UiTextures) -> Picture {
    let mut p = Picture::new(f.size().0, f.size().1);
    p.paint(f, t);
    p
}

/// The covered area in pixels.
fn covered(p: &Picture) -> f32 {
    p.rgba.chunks_exact(4).map(|p| f32::from(p[3])).sum::<f32>() / 255.
}

fn near(a: f32, b: f32, by: f32) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

#[test]
fn neighbours_with_one_sheet_and_one_clip_are_one_batch() {
    let mut t = UiTextures::new();
    let a = t.create(8, 8, sheet(8, 8)).unwrap();
    let b = t.create(8, 8, sheet(8, 8)).unwrap();
    let mut f = frame(100, 100);
    f.rect([0., 0., 10., 10.], WHITE);
    f.image(a, [10., 0., 8., 8.], WHITE);
    f.disc([50., 50.], 9., WHITE);
    f.sprite(a, [0., 0., 4., 4.], [30., 0., 4., 4.], WHITE);
    assert_eq!(f.batches().len(), 1);
    assert_eq!(f.batches()[0].texture, Some(a.id()));
    // The same sheet repeated is another batch, another sheet too, and the order stays.
    f.tile(a, [0., 20., 30., 30.], [0.; 2], 1., WHITE);
    f.image(b, [0., 60., 8., 8.], WHITE);
    f.image(a, [0., 70., 8., 8.], WHITE);
    let ids: Vec<_> = f.batches().iter().map(|b| (b.texture, b.repeat)).collect();
    assert_eq!(
        ids[1..],
        [
            (Some(a.id()), true),
            (Some(b.id()), false),
            (Some(a.id()), false)
        ]
    );
    f.push_clip([0., 0., 50., 50.]);
    f.image(a, [0., 0., 8., 8.], WHITE);
    f.pop_clip();
    assert_eq!(f.batches().len(), 5);
    let end = f.batches().iter().fold(0, |at, b| {
        assert_eq!(b.first, at);
        at + b.count
    });
    assert_eq!(end as usize, f.indices().len());
}

#[test]
fn a_steady_picture_needs_no_new_memory() {
    let mut t = UiTextures::new();
    let a = t.create(8, 8, sheet(8, 8)).unwrap();
    let mut f = UiFrame::new();
    let paint = |f: &mut UiFrame| {
        f.begin((200, 200));
        everything(f, a, a);
    };
    paint(&mut f);
    let first = f.clone();
    let places = |f: &UiFrame| {
        (
            (f.corners.as_ptr(), f.corners.capacity()),
            (f.indices.as_ptr(), f.indices.capacity()),
            (f.shapes.as_ptr(), f.shapes.capacity()),
            (f.rounds.as_ptr(), f.rounds.capacity()),
            (f.batches.as_ptr(), f.batches.capacity()),
        )
    };
    let before = places(&f);
    paint(&mut f);
    assert_eq!(places(&f), before);
    assert_eq!(f, first);
    assert_eq!(f.id(), first.id());
    f.rect([0., 0., 1., 1.], WHITE);
    assert_ne!(f, first);
}

#[test]
fn what_nobody_sees_is_left_out() {
    let mut f = frame(100, 100);
    f.rect([100., 0., 10., 10.], WHITE);
    f.rect([0., -10., 10., 10.], WHITE);
    f.rect([0., 0., 10., 10.], 0x00ff_ffff);
    f.rect([f32::NAN, 0., 10., 10.], WHITE);
    f.push_clip([20., 20., 10., 10.]);
    f.rect([40., 40., 10., 10.], WHITE);
    f.push_clip([50., 50., 10., 10.]);
    f.rect([0., 0., 100., 100.], WHITE);
    assert!(f.is_empty());
}

#[test]
fn clips_nest_and_come_back() {
    let mut f = frame(100, 80);
    f.push_clip([10.4, 10.6, 50., 200.]);
    assert_eq!(f.clip().bounds, [10, 11, 60, 80]);
    f.push_clip([-5., 20., 30., 10.]);
    assert_eq!(f.clip().bounds, [10, 20, 25, 30]);
    f.push_round_clip([20., 25.], 4.);
    assert_eq!(f.clip().bounds, [16, 21, 24, 29]);
    assert_eq!(f.clip().round, 1);
    f.pop_clip();
    f.pop_clip();
    assert_eq!(f.clip().bounds, [10, 11, 60, 80]);
    f.pop_clip();
    assert_eq!(f.clip().bounds, [0, 0, 100, 80]);
    let t = UiTextures::new();
    f.push_clip([10., 10., 5., 5.]);
    f.rect([0., 0., 100., 80.], WHITE);
    f.pop_clip();
    assert_eq!(covered(&painted(&f, &t)), 25.);
}

#[test]
fn fading_multiplies_and_ends() {
    let mut f = frame(10, 10);
    f.push_alpha(0.5);
    f.push_alpha(0.5);
    f.rect([0., 0., 1., 1.], 0xff80_4020);
    f.pop_alpha();
    f.pop_alpha();
    f.rect([1., 0., 1., 1.], 0xff80_4020);
    assert_eq!(f.corners()[0].colour, [32, 16, 8, 64]);
    assert_eq!(f.corners()[4].colour, [128, 64, 32, 255]);
}

#[test]
fn rectangles_and_pictures_fall_exactly_on_their_pixels() {
    let mut t = UiTextures::new();
    let pixels = sheet(8, 6);
    let a = t.create(8, 6, pixels.clone()).unwrap();
    let mut f = frame(40, 30);
    f.rect([1., 2., 3., 4.], 0xff11_2233);
    f.image(a, [10., 10., 8., 6.], WHITE);
    f.sprite(a, [2., 1., 3., 2.], [30., 20., 3., 2.], WHITE);
    let p = painted(&f, &t);
    assert_eq!(covered(&p), 12. + 48. + 6.);
    assert_eq!(p.pixel(1, 2), [0x11, 0x22, 0x33, 255]);
    assert_eq!(p.pixel(3, 5), [0x11, 0x22, 0x33, 255]);
    let texel = |x: usize, y: usize| pixels[(y * 8 + x) * 4..][..4].to_vec();
    for (x, y) in [(0, 0), (7, 0), (0, 5), (7, 5), (3, 2)] {
        assert_eq!(p.pixel(10 + x as u32, 10 + y as u32).to_vec(), texel(x, y));
    }
    assert_eq!(p.pixel(30, 20).to_vec(), texel(2, 1));
    assert_eq!(p.pixel(32, 21).to_vec(), texel(4, 2));
}

#[test]
fn two_halves_with_transparency_leave_no_seam() {
    let mut f = frame(40, 40);
    for i in 0..5 {
        f.rect([i as f32 * 7.3, 0., 7.3, 20.], 0x80ff_ffff);
    }
    f.polygon(&[[3., 22.], [30., 24.], [28., 39.], [5., 36.]], 0x80ff_ffff);
    let p = painted(&f, &UiTextures::new());
    assert!((0..36).all(|x| p.pixel(x, 10)[3] == 128));
    assert!((8..26).all(|x| p.pixel(x, 30)[3] == 128));
}

#[test]
fn marble_goes_on_from_one_field_to_the_next() {
    let mut t = UiTextures::new();
    let a = t.create(16, 16, sheet(16, 16)).unwrap();
    let mut f = frame(60, 20);
    f.tile(a, [0., 0., 60., 20.], [5., 3.], 1., WHITE);
    let mut g = frame(60, 20);
    g.tile(a, [0., 0., 23., 20.], [5., 3.], 1., WHITE);
    g.tile(a, [23., 0., 37., 20.], [5., 3.], 1., WHITE);
    let (f, g) = (painted(&f, &t), painted(&g, &t));
    assert_eq!(f, g);
    assert_eq!(f.pixel(5, 3), f.pixel(21, 19));
}

#[test]
fn nine_parts_keep_their_corners() {
    let mut t = UiTextures::new();
    let pixels = sheet(12, 12);
    let a = t.create(12, 12, pixels.clone()).unwrap();
    let mut f = frame(50, 40);
    f.nine(
        a,
        a.whole(),
        [4., 3., 2., 5.],
        [5., 5., 40., 30.],
        1.,
        WHITE,
    );
    assert_eq!(f.corners().len(), 9 * 4);
    let p = painted(&f, &t);
    assert_eq!(covered(&p), 1200.);
    let texel = |x: usize, y: usize| pixels[(y * 12 + x) * 4..][..4].to_vec();
    assert_eq!(p.pixel(5, 5).to_vec(), texel(0, 0));
    assert_eq!(p.pixel(44, 34).to_vec(), texel(11, 11));
    assert_eq!(p.pixel(43, 7).to_vec(), texel(10, 2));
    // No room: the borders shrink and nothing overlaps.
    f.begin((50, 40));
    f.nine(
        a,
        a.whole(),
        [4., 3., 2., 5.],
        [5., 5., 3., 4.],
        1.,
        0x80ff_ffff,
    );
    near(covered(&painted(&f, &t)), 12. * 128. / 255., 0.1);
}

#[test]
fn soft_shapes_have_the_right_size() {
    let t = UiTextures::new();
    let area = |draw: &dyn Fn(&mut UiFrame)| {
        let mut f = frame(120, 120);
        draw(&mut f);
        covered(&painted(&f, &t))
    };
    let c = [60.3, 59.6];
    near(area(&|f| f.disc(c, 40., WHITE)), PI * 1600., 8.);
    near(
        area(&|f| f.ring(c, 40., 3., WHITE)),
        PI * (1600. - 1369.),
        8.,
    );
    near(area(&|f| f.ring(c, 40., 0.5, WHITE)), PI * 39.5, 4.);
    let part = |f: &mut UiFrame| f.arc(c, 40., 6., 1., 1. + TAU * 0.7, WHITE);
    near(area(&part), 0.7 * PI * (1600. - 1156.), 8.);
    near(
        area(&|f| f.slice(c, 40., 0., TAU * 0.75, WHITE)),
        0.75 * PI * 1600.,
        10.,
    );
    let r = [20., 30., 60., 40.];
    near(area(&|f| f.diamond(r, WHITE, 0., 0)), 1200., 4.);
    near(area(&|f| f.diamond(r, WHITE, 3., WHITE)), 1200., 10.);
    near(area(&|f| f.rounded(r, 0., WHITE, 0., 0)), 2400., 0.01);
    let corners = 100. * (4. - PI);
    near(
        area(&|f| f.rounded(r, 10., WHITE, 2., WHITE)),
        2400. - corners,
        4.,
    );
    near(
        area(&|f| f.line([10., 10.], [70., 90.], 3., 1., WHITE)),
        300.,
        3.,
    );
    near(
        area(&|f| f.line([10., 10.], [70., 90.], 0.4, 1., WHITE)),
        40.,
        2.,
    );
    let square = [[20., 20.], [100., 30.], [90., 90.], [10., 80.]];
    near(area(&|f| f.polygon(&square, WHITE)), 4900., 5.);
    let turned = [square[3], square[2], square[1], square[0]];
    near(area(&|f| f.polygon(&turned, WHITE)), 4900., 5.);
}

#[test]
fn a_timer_runs_clockwise_from_the_top() {
    let mut f = frame(100, 100);
    f.arc([50., 50.], 40., 8., 0., PI * 0.5, WHITE);
    let p = painted(&f, &UiTextures::new());
    assert_eq!(p.pixel(75, 24)[3], 255);
    assert_eq!(p.pixel(24, 24)[3], 0);
    assert_eq!(p.pixel(75, 75)[3], 0);
    f.begin((100, 100));
    f.slice([50., 50.], 40., 0., TAU * 0.75, WHITE);
    let p = painted(&f, &UiTextures::new());
    assert_eq!(p.pixel(50, 50)[3], 255);
    assert_eq!(
        [p.pixel(80, 30)[3], p.pixel(30, 70)[3], p.pixel(30, 30)[3]],
        [255, 255, 0]
    );
}

#[test]
fn a_shadow_fades_to_both_sides_and_light_only_outwards() {
    let r = [30., 30., 40., 40.];
    let mut f = frame(100, 100);
    f.shadow(r, 4., 12., 0xff00_0000);
    let p = painted(&f, &UiTextures::new());
    let row: Vec<_> = (10..50).map(|x| p.pixel(x, 50)[3]).collect();
    assert!(row.is_sorted() && row[0] == 0 && row[39] == 255);
    near(
        f32::from(p.pixel(30, 50)[3]) + f32::from(p.pixel(29, 50)[3]),
        255.,
        4.,
    );
    f.begin((100, 100));
    f.glow(r, 4., 12., WHITE);
    let p = painted(&f, &UiTextures::new());
    assert_eq!(p.pixel(50, 50)[3], 0);
    assert!(p.pixel(29, 50)[3] > 240 && p.pixel(20, 50)[3] > 0 && p.pixel(17, 50)[3] == 0);
}

#[test]
fn a_round_clip_cuts_a_picture_to_a_disc() {
    let mut f = frame(100, 100);
    f.push_round_clip([50., 50.], 30.);
    f.rect([0., 0., 100., 100.], WHITE);
    f.pop_clip();
    let p = painted(&f, &UiTextures::new());
    near(covered(&p), PI * 900., 8.);
    let edge = p.pixel(28, 29)[3];
    assert!(edge > 0 && edge < 255, "{edge}");
}

#[test]
fn a_path_has_even_dashes_and_no_hole_in_its_bends() {
    let points = [[10., 20.], [80., 20.], [80., 20.], [80., 90.]];
    let mut f = frame(100, 100);
    f.path(&points, 6., WHITE, None);
    let p = painted(&f, &UiTextures::new());
    near(covered(&p), 140. * 6., 5.);
    assert_eq!(p.pixel(79, 21)[3], 255);
    f.begin((100, 100));
    let dash = Dash {
        on: 5.,
        off: 5.,
        shift: 0.,
    };
    f.path(&points, 6., WHITE, Some(dash));
    let p = painted(&f, &UiTextures::new());
    near(covered(&p), 70. * 6., 8.);
    // A dash just before the bend is as straight as the others.
    assert_eq!([18, 20, 22].map(|y| p.pixel(72, y)[3]), [255; 3]);
    assert_eq!([18, 20, 22].map(|y| p.pixel(67, y)[3]), [0; 3]);
    assert_eq!((p.pixel(12, 20)[3], p.pixel(17, 20)[3]), (255, 0));
}

#[test]
fn a_strip_of_the_ground_gets_wider_and_fades() {
    let mut f = frame(100, 100);
    let bend = |y: f32, half: f32, along: f32, colour: u32| Bend {
        left: [50. - half, y],
        right: [50. + half, y],
        along,
        colour,
    };
    f.strip(
        None,
        &[
            bend(10., 5., 0., 0x00ff_ffff),
            bend(50., 10., 40., WHITE),
            bend(90., 20., 80., WHITE),
        ],
        None,
    );
    let p = painted(&f, &UiTextures::new());
    assert!(p.pixel(50, 12)[3] < 20 && p.pixel(50, 30)[3].abs_diff(131) < 5);
    assert_eq!((p.pixel(38, 80)[3], p.pixel(36, 55)[3]), (255, 0));
}

#[test]
fn textures_remember_what_changed() {
    let mut t = UiTextures::new();
    let a = t.create_empty(64, 64).unwrap();
    let seen = t.items()[&a.id()].revision;
    let changes = |t: &UiTextures, seen| -> Option<Vec<[u32; 4]>> {
        t.items()[&a.id()].changes_since(seen).map(|c| c.collect())
    };
    assert_eq!(changes(&t, seen), Some(vec![]));
    t.write(a, [0, 0, 8, 8], &sheet(8, 8)).unwrap();
    t.write(a, [8, 0, 8, 8], &sheet(8, 8)).unwrap();
    t.write(a, [40, 40, 2, 2], &sheet(2, 2)).unwrap();
    assert_eq!(changes(&t, seen), Some(vec![[0, 0, 16, 8], [40, 40, 2, 2]]));
    assert_eq!(changes(&t, 0), None);
    let now = t.items()[&a.id()].revision;
    assert_eq!(changes(&t, now), Some(vec![]));
    let mut f = frame(20, 20);
    f.sprite(a, [8., 0., 8., 8.], [0., 0., 8., 8.], WHITE);
    let p = painted(&f, &t);
    assert_eq!(p.pixel(3, 2).to_vec(), sheet(8, 8)[(2 * 8 + 3) * 4..][..4]);
    // Far behind: everything again.
    for i in 0..600 {
        let at = [i % 2 * 60, i % 3 * 30, 2, 2];
        t.write(a, at, &sheet(2, 2)).unwrap();
    }
    assert_eq!(changes(&t, now), None);
}

#[test]
fn textures_refuse_what_does_not_fit() {
    let mut t = UiTextures::new();
    assert!(t.create(0, 4, vec![]).is_err());
    assert!(t.create_empty(MAX_SIDE + 1, 4).is_err());
    assert!(t.create(4, 4, vec![0; 63]).is_err());
    let a = t.create_empty(4, 4).unwrap();
    assert!(t.write(a, [2, 2, 3, 1], &[0; 12]).is_err());
    assert!(t.write(a, [u32::MAX, 0, 1, 1], &[0; 4]).is_err());
    let live = t.target(4, 4).unwrap();
    assert!(t.write(live, [0, 0, 1, 1], &[0; 4]).is_err());
    let b = t.replace(a, 2, 2, vec![255; 16]).unwrap();
    assert_eq!((b.id(), b.size()), (a.id(), (2, 2)));
    let mut f = frame(8, 4);
    f.image(b, [0., 0., 2., 2.], WHITE);
    f.image(live, [4., 0., 4., 4.], WHITE);
    let p = painted(&f, &t);
    assert_eq!((p.pixel(1, 1), p.pixel(6, 2)), ([255; 4], NO_PIXELS));
    // Gone: the picture is missing, its neighbours are not.
    t.remove(b);
    assert!(t.replace(b, 2, 2, vec![255; 16]).is_err());
    f.begin((8, 4));
    f.image(b, [0., 0., 2., 2.], WHITE);
    f.rect([4., 0., 2., 2.], WHITE);
    assert_eq!(covered(&painted(&f, &t)), 4.);
}

#[test]
fn only_the_changed_part_is_sent() {
    let old = vec![0u8; 20_000];
    assert_eq!(changed_range(&old, &old), None);
    assert_eq!(changed_range(&old, &old[..9000]), None);
    let mut new = old.clone();
    new[5000] = 1;
    assert_eq!(changed_range(&old, &new), Some(4096..8192));
    new[19_999] = 1;
    assert_eq!(changed_range(&old, &new), Some(4096..20_000));
    assert_eq!(changed_range(&[], &new[..10]), Some(0..10));
    assert_eq!(changed_range(&old, &[]), None);
}

/// Every kind of call once, on 200 x 200.
pub(crate) fn everything(f: &mut UiFrame, a: UiTexture, b: UiTexture) {
    f.tile(b, [0., 0., 200., 200.], [3., 7.], 1.5, WHITE);
    f.shadow([20., 20., 80., 50.], 6., 9., 0xb000_0000);
    f.rounded_gradient(
        [20., 20., 80., 50.],
        6.,
        [0xff40_1010, 0xff20_0808, 0xc010_0404, 0xc030_0808],
        1.5,
        0xffc8_a040,
    );
    f.gradient(
        [110., 10., 40., 20.],
        [0xffff_0000, 0xff00_ff00, 0xff00_00ff, 0x4000_0000],
    );
    f.border([110., 10., 40., 20.], 1., 0xffff_ffff);
    f.image(a, [160., 10., a.size().0 as f32, a.size().1 as f32], WHITE);
    f.sprite(a, [1., 1., 5., 5.], [155., 40., 30.5, 25.25], 0xc0ff_c080);
    f.sprite_at(
        a,
        a.whole(),
        [[120., 40.], [140., 45.], [135., 65.], [115., 60.]],
        WHITE,
    );
    f.image_rounded(a, a.whole(), [30., 30., 30., 30.], 15., WHITE);
    f.nine(
        a,
        a.whole(),
        [2., 2., 2., 2.],
        [64.5, 30., 30., 33.],
        2.,
        WHITE,
    );
    f.line([10., 80.], [90., 110.5], 2.2, 1., 0xffff_e080);
    f.line([10., 90.], [90., 120.], 6., 5., 0x8080_e0ff);
    f.disc([30., 140.], 14.4, 0xe0b0_1e39);
    f.ring([65., 140.], 15., 2., 0xffff_ffff);
    f.arc([100., 140.], 15.5, 4., 0.4, 4.9, 0xff40_ff90);
    f.arc([100., 140.], 9., 3., 5., 6., 0xff40_ff90);
    f.slice([135., 140.], 14., 0., 5., 0xa000_0000);
    f.diamond([155., 125., 24., 30.], 0xff30_4060, 2., 0xffe0_e0ff);
    f.glow([110., 75., 60., 25.], 5., 8., 0xffff_4020);
    f.polygon(&[[10., 160.], [40., 165.], [22., 190.]], 0xffff_ffff);
    f.push_alpha(0.6);
    let dash = Dash {
        on: 6.,
        off: 4.,
        shift: 2.5,
    };
    f.path(
        &[[50., 165.], [90., 170.], [100., 195.]],
        5.,
        0xffff_d060,
        Some(dash),
    );
    f.path(&[[60., 185.], [80., 190.]], 0.6, 0xffff_ffff, None);
    f.pop_alpha();
    f.push_round_clip([150., 175.], 20.);
    f.image(b, [120., 150., 60., 50.], WHITE);
    f.push_clip([140., 170., 100., 10.]);
    f.rect([0., 0., 200., 200.], 0x80ff_0000);
    f.pop_clip();
    f.pop_clip();
}
