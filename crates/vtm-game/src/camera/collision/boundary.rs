//! Close open ends of the modelled world, including the sides of paths
//! with no drawn wall. Only the outside of the union of the sector hulls
//! should obstruct a lens. Shared faces and portals must stay open.
use super::{Triangle, Vec3, add, cross, dot, lerp, normalise, scale, sub};
use vtm_formats::world::nil::{Plane, Sector};

type Polygon = Vec<Vec3>;

fn clip(poly: &[Vec3], plane: &Plane, offset: f32, inside: bool) -> Polygon {
    let sign = if inside { 1. } else { -1. };
    let side = |p| sign * (dot(plane.normal, p) - plane.d + offset);
    let mut result = Vec::new();
    if let Some(&start) = poly.last() {
        let mut a = start;
        let mut d = side(a);
        for &b in poly {
            let e = side(b);
            if (d >= 0.) != (e >= 0.) {
                result.push(lerp(a, b, d / (d - e)));
            }
            if e >= 0. {
                result.push(b);
            }
            a = b;
            d = e;
        }
    }
    result
}

fn face(hull: &[Plane], index: usize, extent: f32) -> Polygon {
    let plane = &hull[index];
    let n = plane.normal;
    let centre = scale(n, plane.d / dot(n, n));
    let axis = if n[2].abs() > 0.9 {
        [0., 1., 0.]
    } else {
        [0., 0., 1.]
    };
    let u = scale(normalise(cross(axis, n)), extent);
    let v = cross(n, u);
    let mut poly = vec![
        sub(sub(centre, u), v),
        sub(add(centre, u), v),
        add(add(centre, u), v),
        add(sub(centre, u), v),
    ];
    for (j, p) in hull.iter().enumerate() {
        if j != index {
            poly = clip(&poly, p, 0., true);
        }
        if poly.len() < 3 {
            break;
        }
    }
    poly
}

// Keep each exterior fragment, clipping the remainder against the next
// plane. A tiny outward probe distinguishes a shared floor from an outer
// face coplanar with a second hull. Allow for quantised portal vertices.
fn subtract(mut poly: Polygon, n: Vec3, hull: &[Plane], out: &mut Vec<Polygon>) {
    let shift = |p: &Plane| 0.03 - 0.1 * dot(n, p.normal);
    if hull
        .iter()
        .any(|p| poly.iter().all(|&q| dot(p.normal, q) - p.d + shift(p) < 0.))
    {
        out.push(poly);
        return;
    }
    for p in hull {
        let offset = shift(p);
        if poly.iter().all(|&q| dot(p.normal, q) - p.d + offset >= 0.) {
            continue;
        }
        let outside = clip(&poly, p, offset, false);
        if outside.len() >= 3 {
            out.push(outside);
        }
        poly = clip(&poly, p, offset, true);
        if poly.len() < 3 {
            break;
        }
    }
}

pub(super) fn append(sectors: &[Sector], output: &mut Vec<Triangle>) {
    let extent = 2048.
        + 2. * sectors
            .iter()
            .flat_map(|s| &s.vertices)
            .flatten()
            .fold(0.0_f32, |d, x| d.max(x.abs()));
    for (i, s) in sectors.iter().enumerate() {
        for (index, p) in s.hull_planes.iter().enumerate() {
            if dot(p.normal, p.normal) < 0.01 {
                continue;
            }
            let poly = face(&s.hull_planes, index, extent);
            if poly.len() < 3 {
                continue;
            }
            let mut pieces = vec![poly];
            let mut next = Vec::new();
            for (j, other) in sectors.iter().enumerate() {
                if j == i || other.hull_planes.is_empty() {
                    continue;
                }
                for piece in pieces.drain(..) {
                    subtract(piece, p.normal, &other.hull_planes, &mut next);
                }
                std::mem::swap(&mut pieces, &mut next);
                if pieces.is_empty() {
                    break;
                }
            }
            for piece in pieces {
                for j in 2..piece.len() {
                    if let Some(t) = Triangle::new([piece[0], piece[j - 1], piece[j]]) {
                        output.push(t);
                    }
                }
            }
        }
    }
}
