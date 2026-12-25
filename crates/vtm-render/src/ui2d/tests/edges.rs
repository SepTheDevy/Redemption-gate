//! The edges of the parts of a sheet, sizes below zero and numbers that are none.
use super::*;

/// Three parts of 4 x 4 beside each other: red, green, blue.
pub(crate) fn three_parts(t: &mut UiTextures) -> UiTexture {
    let row = [0xffff_0000, 0xff00_ff00, 0xff00_00ff].map(|c| [c; 4]);
    t.create(12, 4, premultiply(&row.concat().repeat(4)))
        .unwrap()
}

/// The green one of [`three_parts`] by every call that draws a part, `step` quarters of a pixel further.
pub(crate) fn green_parts(f: &mut UiFrame, a: UiTexture, step: u32) {
    let green: Area = [4., 0., 4., 4.];
    let (at, wide) = (5. + step as f32 * 0.13, 3. + step as f32 * 0.37);
    f.sprite(a, green, [at, 1., wide, 9.], WHITE);
    let four = [[at, 13.], [at + wide, 15.], [30., 30.], [4., 28.]];
    f.sprite_at(a, green, four, WHITE);
    f.image_rounded(a, green, [at, 31.3, wide, 9.], 2., WHITE);
    f.nine(a, green, [1.; 4], [at, 42.4, wide, 9.], 1.3, WHITE);
    // Mirrored, and a part thinner than a pixel.
    f.sprite(a, [8., 0., -4., 4.], [at, 53.3, wide, 5.], WHITE);
    f.sprite(a, [5.2, 1., 0.3, 1.], [at, 60.3, wide, 3.], WHITE);
}

#[test]
fn parts_of_a_sheet_never_show_their_neighbours() {
    let mut t = UiTextures::new();
    let a = three_parts(&mut t);
    let mut f = frame(40, 64);
    for step in 0..40 {
        f.begin((40, 64));
        green_parts(&mut f, a, step);
        let p = painted(&f, &t);
        assert!(covered(&p) > 200.);
        for q in p.rgba.chunks_exact(4) {
            assert_eq!((q[0], q[1], q[2]), (0, q[3], 0), "a neighbour shows");
        }
    }
    // At its own size on whole pixels a part needs no limit, and a whole texture has no neighbours.
    f.begin((40, 64));
    f.sprite(a, [4., 0., 4., 4.], [7., 9., 4., 4.], WHITE);
    f.image(a, [7.5, 9., 30., 4.], WHITE);
    f.nine(a, a.whole(), [1.; 4], [7.5, 9., 30., 9.], 1., WHITE);
    assert_eq!(f.shapes().len(), 1);
}

#[test]
fn a_textured_strip_does_not_show_its_other_side() {
    let mut t = UiTextures::new();
    let rows = [[0xffff_0000; 4], [0xffff_0000; 4], [0xff00_00ff; 4]];
    let a = t.create(4, 3, premultiply(&rows.concat())).unwrap();
    let mut f = frame(40, 40);
    let bend = |x: f32| Bend {
        left: [x, 10.4],
        right: [x, 22.4],
        along: x,
        colour: WHITE,
    };
    f.strip(Some(a), &[bend(2.), bend(38.)], None);
    let p = painted(&f, &t);
    for x in 3..37 {
        assert_eq!(p.pixel(x, 10)[2], 0, "blue at the red side");
        assert_eq!(p.pixel(x, 22)[0], 0, "red at the blue side");
    }
}

/// Every call with `r` as its place and `v` as its other lengths.
fn every_call(f: &mut UiFrame, a: UiTexture, r: Area, v: f32) {
    let (p, q) = ([r[0], r[1]], [r[2], r[3]]);
    let (part, half) = ([2., 2., 8., 8.], 0x80ff_ffff);
    let bends = [p, q].map(|p| Bend {
        left: p,
        right: [p[0] + v, p[1]],
        along: v,
        colour: WHITE,
    });
    let dash = Some(Dash {
        on: v,
        off: 2.,
        shift: v,
    });
    f.rect(r, WHITE);
    f.gradient(r, [WHITE; 4]);
    f.border(r, v, WHITE);
    f.image(a, r, WHITE);
    f.sprite(a, part, r, WHITE);
    f.sprite(a, r, part, WHITE);
    f.sprite_at(a, part, [p, q, [9., 3.], [v, v]], WHITE);
    f.image_rounded(a, part, r, v, WHITE);
    f.image_rounded(a, r, part, v, WHITE);
    f.tile(a, r, [v, 1.], v, WHITE);
    f.nine(a, part, [v; 4], r, v, WHITE);
    f.nine(a, r, [1.; 4], part, 1., WHITE);
    f.line(p, q, v, v, WHITE);
    f.disc(p, r[2], WHITE);
    f.ring(p, r[2], v, WHITE);
    f.arc(p, r[2], v, r[3], v, WHITE);
    f.slice(p, r[2], r[3], v, WHITE);
    f.diamond(r, WHITE, v, half);
    f.rounded(r, v, WHITE, v, half);
    f.shadow(r, v, v, WHITE);
    f.glow(r, v, v, WHITE);
    f.polygon(&[p, q, [v, 1.]], WHITE);
    f.strip(Some(a), &bends, dash);
    f.path(&[p, q, [v, 1.]], v, WHITE, dash);
}

#[test]
fn wild_numbers_do_no_harm() {
    let mut t = UiTextures::new();
    let a = t.create(16, 12, sheet(16, 12)).unwrap();
    let least = [f32::NEG_INFINITY, f32::MIN, -1e9, -3., -0.];
    let most = [1e-30, 1e9, f32::MAX, f32::INFINITY, f32::NAN];
    let mut f = frame(20, 20);
    for v in least.into_iter().chain(most) {
        for k in 0..4 {
            f.begin((20, 20));
            let mut r = [3., 4., 9., 8.];
            every_call(&mut f, a, r, v);
            r[k] = v;
            every_call(&mut f, a, r, 2.);
            every_call(&mut f, a, r, v);
            f.push_clip(r);
            f.push_rounded_clip(r, v);
            f.push_alpha(v);
            every_call(&mut f, a, [3., 4., 9., 8.], 2.);
            f.pop_alpha();
            f.pop_clip();
            f.pop_clip();
            for c in f.corners() {
                let all = [c.pos, c.uv, c.local].concat();
                assert!(all.iter().all(|v| v.is_finite()), "{c:?} from {v}");
            }
            painted(&f, &t);
        }
    }
}

#[test]
fn a_size_below_zero_draws_nothing() {
    let mut t = UiTextures::new();
    let a = t.create(16, 12, sheet(16, 12)).unwrap();
    let mut f = frame(40, 40);
    for r in [[20., 20., -9., 9.], [20., 20., 9., -9.], [20., 20., 0., 9.]] {
        f.rect(r, WHITE);
        f.gradient(r, [WHITE; 4]);
        f.border(r, 1., WHITE);
        f.image(a, r, WHITE);
        f.sprite(a, [1., 1., 4., 4.], r, WHITE);
        f.tile(a, r, [0.; 2], 1., WHITE);
        f.nine(a, a.whole(), [2.; 4], r, 1., WHITE);
        f.rounded(r, 2., WHITE, 1., WHITE);
    }
    assert!(f.is_empty(), "{:?}", f.batches());
}
