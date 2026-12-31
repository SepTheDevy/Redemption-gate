//! Hit-test the same skinned NOD triangles that are drawn in the panel.
//! Cache the depth-tested regions while the camera and stand pose are fixed.
use super::*;
use crate::scene3d::{MenuView, place_vertex};
use render::world3d::projection::{CameraFrame, CameraRect, Vertex, project};
use vtm_formats::nod::Nod;
use vtm_game::anim::pose::{
    Affine, BonePose, HeadPart, bone_world, chin_height, head_corners, skin_transforms,
};

pub(in crate::gate) const AREA: Box2 = [110, 513, 216, 190];
const W: usize = AREA[2] as usize;
const H: usize = AREA[3] as usize;

#[derive(Default)]
pub(in crate::gate) struct BodyMap {
    camera: Option<(Kind, usize, f32, CameraFrame)>,
    pub(in crate::gate) yaw: f32,
    spans: Vec<(Box2, Location)>,
    edges: Vec<(Point, Location)>,
    vitals: Vec<(Point, Location)>,
}

// Bone numbers refer to the original NOD, before posing. A role can have
// different bodies (for example, two archivists), and unrelated creatures
// sometimes have the same joint count. Resolve the species first.
struct Rig {
    chest: usize,
    region: fn(u8) -> Location,
}

fn anatomy(kind: Kind, bones: usize) -> Rig {
    use Location::*;
    use Resident as R;
    macro_rules! rig {
        ($chest:literal, $head:pat, $arms:pat, $hands:pat, $legs:pat) => {
            Rig {
                chest: $chest,
                region: |bone| match bone {
                    $head => Head,
                    $arms => Arm,
                    $hands => Hand,
                    $legs => Leg,
                    _ => Body,
                },
            }
        };
    }
    match kind {
        Kind::Rat | Kind::Leader => rig!(3, 5 | 6, 7 | 8 | 10 | 11, 9 | 12, 13..=20),
        Kind::Szlachta | Kind::Captain | Kind::Resident(R::Sculpted | R::BoneWarden) => {
            rig!(9, 17..=19, 20|21|26|27, 22..=25|28..=31, 1..=8)
        }
        Kind::WarGhoul | Kind::Resident(R::WarBeast) => {
            rig!(1, 18..=21, 4..=6|9..=11, 7|8|12..=17, 22..=29)
        }
        Kind::Ahzra => rig!(9, 20..=22, 10|11|15|16|28..=31, 12..=14|17..=19, 1..=6|43..=47),
        Kind::Resident(R::Wolf | R::Hellhound) => rig!(11, 13..=18, 19..=21|23..=25, 22|26, 1..=8),
        Kind::Resident(R::Vozhd) => {
            rig!(1, 4..=8, 9..=11|24..=28|41|42|44|45, 12..=23|29..=40|43|46, 55..=60)
        }
        Kind::Resident(R::Vukodlak) => rig!(2, 4..=14, 15..=17|34..=36, 18..=33|37..=52, 57..=60),
        Kind::Resident(R::Zulo) => rig!(14, 35..=39, 16..=18|40..=42, 19..=34|43..=58, 1..=12),
        Kind::Resident(R::Alligator) => rig!(1, 4..=7, 8..=10|12..=14, 11|15, 25..=36),
        Kind::Resident(R::Hopper | R::VileHopper | R::BroodHopper) => {
            rig!(2, 4..=7, 8..=10|15..=17, 11..=14|18..=21, 22..=29)
        }
        Kind::Resident(R::Spider | R::SewerSpider) => {
            rig!(0, 33..=39, 13..=15|29..=31, 16|32, 1..=12|17..=28)
        }
        Kind::Resident(R::Gargoyle) => rig!(15, 29..=32, 17|18|23|24, 19..=22|25..=28, 1..=8),
        Kind::Resident(R::Maqqabah) => rig!(8, 10|11, 12..=14|26..=28, 15..=25|29..=39, 1..=6),
        Kind::Resident(R::Viper | R::Cobra) => Rig {
            chest: 2,
            region: |b| if (5..=20).contains(&b) { Head } else { Body },
        },
        Kind::Resident(R::Underprince) => {
            rig!(10, 12..=16, 17..=19|36..=38, 20..=35|39..=54, 1..=8)
        }
        _ => match bones {
            35 => rig!(10, 12..=16, 21|22|27|28, 23..=26|29..=32, 1..=8),
            36 => rig!(8, 21..=25, 10|11|16|17, 12..=15|18..=20, 1..=6),
            37 => rig!(10, 12..=16, 17..=19|26..=28, 20..=25|29..=34, 1..=8),
            40 => rig!(15, 17..=20, 21|22|26|27, 23..=25|28..=30, 1..=8),
            44 => rig!(0, 1..=3, 4..=6|19..=21, 7..=18|22..=33, 36..=43),
            48 => rig!(10, 21..=28, 12|13|29|30, 14..=20|31..=37, 1..=8),
            _ => Rig {
                chest: 9,
                region: |_| Body,
            },
        },
    }
}

// Use the same posed head as the hit picker. In particular Samuel's idle
// pose is off the root axis. Centre a little below the face for shoulders.
pub(in crate::gate) fn bust(
    kind: Kind,
    model: &Nod,
    pose: &[BonePose],
    turn: &[[f32; 3]; 3],
) -> Option<[f64; 3]> {
    let rig = anatomy(kind, model.bones.len());
    let head = |bone: u8| (rig.region)(bone) == Location::Head;
    frame_head(model, pose, turn, &head)
}

/// Where a portrait is taken from, and the middle of the face on it.
pub(in crate::gate) struct Sitting {
    pub(in crate::gate) camera: [f64; 3],
    pub(in crate::gate) face: [f64; 3],
}

/// The same for anybody who speaks. `head` is the bone that the motions of the
/// model name so, and everything below it belongs to the head.
pub(in crate::gate) fn speaker(
    model: &Nod,
    pose: &[BonePose],
    turn: &[[f32; 3]; 3],
    head: i32,
) -> Option<Sitting> {
    let neck = usize::try_from(head).ok().filter(|n| *n > 0)?;
    frame_face(model, pose, turn, neck)
}

/// How much higher than a head its portrait is, and the air above the crown as a part of the portrait.
const PORTRAIT: f64 = 1.45;
const AIR: f64 = 0.06;

/// Long hair, a veil or a cape hang from the head as well. They must not push the camera away, so this
/// picture is measured from the chin to the crown.
fn frame_face(
    model: &Nod,
    pose: &[BonePose],
    turn: &[[f32; 3]; 3],
    head: usize,
) -> Option<Sitting> {
    let object = Affine {
        r: turn.map(|row| row.map(f64::from)),
        t: [0.; 3],
    };
    let bones = bone_world(model, pose);
    let neck = object.apply(bones.get(head)?.t)[2];
    let skin = skin_transforms(model, &bones, &object);
    let (mut all, mut bare, mut mouth) = (Vec::new(), Vec::new(), Vec::new());
    for (v, part) in head_corners(model, head) {
        let p = place_vertex(model, Some(&skin), &object, v).0;
        all.push(p);
        if part != HeadPart::Hair {
            bare.push(p);
        }
        if part == HeadPart::Mouth {
            mouth.push(p);
        }
    }
    if bare.is_empty() {
        bare.clone_from(&all);
    }
    let span = |points: &[[f64; 3]], axis: usize| {
        (points.iter().map(|p| p[axis])).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(v), b.max(v))
        })
    };
    let crown = span(&all, 2).1.min(neck + 25.);
    let chin = chin_height(span(&bare, 2).0, span(&mouth, 2).0, neck);
    bare.retain(|p| (chin..=crown).contains(&p[2]));
    let (mut across, mut along) = (span(&bare, 0), span(&bare, 1));
    if !mouth.is_empty() {
        let (left, right) = span(&mouth, 0);
        let (middle, lips) = ((left + right) * 0.5, span(&mouth, 1).1);
        across = (across.0.max(middle - 8.), across.1.min(middle + 8.));
        along = (along.0.max(lips - 14.), along.1.min(lips + 3.));
    }
    let tall = (crown - chin).max(8.) * PORTRAIT;
    // The lens of the portraits opens 30 degrees and looks down by a little more than 7.
    let depth = tall / (2. * 15f64.to_radians().tan());
    let face = [
        (across.0 + across.1) * 0.5,
        (along.0 + along.1) * 0.5,
        crown + tall * (AIR - 0.5),
    ];
    let [x, y, z] = face;
    face.iter().all(|v| v.is_finite()).then_some(Sitting {
        camera: [x, y + depth, z + depth * 0.1286],
        face,
    })
}

/// The turn that stands a figure up which lies in its pose, on its back and
/// with the face to the sky. None for whoever stands, sits, kneels or stoops.
pub(in crate::gate) fn risen(model: &Nod, pose: &[BonePose], head: i32) -> Option<[[f64; 3]; 3]> {
    let bones = bone_world(model, pose);
    let head = bones.get(usize::try_from(head).ok()?)?.t;
    let root = bones.first()?.t;
    let low = bones.iter().map(|b| b.t[2]).fold(f64::INFINITY, f64::min);
    lying(std::array::from_fn(|i| head[i] - root[i]), root[2] - low)
}
/// `up` leads from the hips to the head. The hips of someone who lies are on
/// the ground. Whoever stoops carries them high above the feet.
fn lying(up: [f64; 3], hips: f64) -> Option<[[f64; 3]; 3]> {
    let long = up.iter().map(|v| v * v).sum::<f64>().sqrt();
    if long < 1. || up[2] / long > 0.35 || hips > 30. {
        return None;
    }
    let body = up.map(|v| v / long);
    // Where the chest points: up, as far as the body does not.
    let chest: [f64; 3] = std::array::from_fn(|i| f64::from(i == 2) - body[2] * body[i]);
    let wide = chest.iter().map(|v| v * v).sum::<f64>().sqrt();
    let chest = chest.map(|v| v / wide.max(1e-6));
    let side = std::array::from_fn(|i| {
        let (a, b) = ((i + 1) % 3, (i + 2) % 3);
        chest[a] * body[b] - chest[b] * body[a]
    });
    Some([side, chest, body])
}

fn frame_head(
    model: &Nod,
    pose: &[BonePose],
    turn: &[[f32; 3]; 3],
    head: &dyn Fn(u8) -> bool,
) -> Option<[f64; 3]> {
    let object = Affine {
        r: turn.map(|row| row.map(f64::from)),
        t: [0.; 3],
    };
    let skin = skin_transforms(model, &bone_world(model, pose), &object);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in model.vertices.iter().filter(|v| head(v.bone)) {
        let p = place_vertex(model, Some(&skin), &object, v).0;
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let [x, y, z]: [f64; 3] = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
    let depth = ((hi[2] - lo[2]).max(hi[0] - lo[0]) * 3.6 + (hi[1] - lo[1]) * 0.4).clamp(35., 680.);
    [x, y, z]
        .into_iter()
        .all(f64::is_finite)
        .then_some([x, y + depth, z + depth * 0.04])
}

fn edge(a: Vertex, b: Vertex, x: f64, y: f64) -> f64 {
    (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
}

fn rasterize(tri: [(Vertex, Location); 3], pixels: &mut [Option<Location>], depth: &mut [f64]) {
    let [(a, la), (b, lb), (c, lc)] = tri;
    let area = edge(a, b, c.x, c.y);
    if area.abs() < 1e-6 {
        return;
    }
    let x0 = a.x.min(b.x).min(c.x).floor() as usize;
    let x1 = (a.x.max(b.x).max(c.x).ceil() as usize).min(W);
    let y0 = a.y.min(b.y).min(c.y).floor() as usize;
    let y1 = (a.y.max(b.y).max(c.y).ceil() as usize).min(H);
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let u = edge(b, c, px, py) / area;
            let v = edge(c, a, px, py) / area;
            let w = 1. - u - v;
            if u.min(v).min(w) < -1e-6 {
                continue;
            }
            // Inverse distance is linear in screen space. A rear arm cannot
            // steal a click intended for the chest in front of it.
            let (u, v, w) = (u * a.rhw, v * b.rhw, w * c.rhw);
            let d = u + v + w;
            let index = y * W + x;
            if d <= depth[index] {
                continue;
            }
            depth[index] = d;
            let winner = if la == lb {
                if u + v >= w { la } else { lc }
            } else if la == lc {
                if u + w >= v { la } else { lb }
            } else if lb == lc {
                if v + w >= u { lb } else { la }
            } else if u >= v && u >= w {
                la
            } else if v >= w {
                lb
            } else {
                lc
            };
            pixels[index] = Some(winner);
        }
    }
}

fn fit(view: &mut MenuView, points: &[[f64; 3]], rect: &CameraRect) {
    let mut camera = view.camera;
    camera.pos = [0.; 3];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        let q = camera.eye(*p);
        for j in 0..3 {
            lo[j] = lo[j].min(q[j]);
            hi[j] = hi[j].max(q[j]);
        }
    }
    if !lo.into_iter().chain(hi).all(f64::is_finite) {
        return;
    }
    let cx = (lo[0] + hi[0]) * 0.5;
    let cy = (lo[1] + hi[1]) * 0.5;
    let focal = f64::from(view.lens.focal(rect));
    let mut z = lo[2] - f64::from(view.lens.near) - 5.;
    for p in points {
        let q = camera.eye(*p);
        let half_x = (q[0] - cx).abs() / (W as f64 * 0.435);
        let half_y = (q[1] - cy).abs() / (H as f64 * 0.440);
        z = z.min(q[2] - focal * half_x.max(half_y));
    }
    camera.pos =
        std::array::from_fn(|i| camera.right[i] * cx + camera.up[i] * cy + camera.forward[i] * z);
    view.camera = camera;
}

impl BodyMap {
    pub(in crate::gate) fn project(
        &mut self,
        kind: Kind,
        model: &Nod,
        pose: &[BonePose],
        turn: &[[f32; 3]; 3],
        fixed: bool,
        view: &mut MenuView,
    ) {
        if fixed
            && let Some((actor, count, angle, camera)) = self.camera
            && count == model.vertices.len()
            && actor == kind
            && angle == self.yaw
        {
            view.camera = camera;
            return;
        }
        let object = Affine {
            r: turn.map(|row| row.map(f64::from)),
            t: [0.; 3],
        };
        let bones = bone_world(model, pose);
        let skin = skin_transforms(model, &bones, &object);
        let points: Vec<_> = model
            .vertices
            .iter()
            .map(|v| place_vertex(model, Some(&skin), &object, v).0)
            .collect();
        let rect = CameraRect::from_size(0, 0, W as u32, H as u32);
        fit(view, &points, &rect);
        self.camera = fixed.then_some((kind, model.vertices.len(), self.yaw, view.camera));
        let rig = anatomy(kind, model.bones.len());
        let verts: Vec<_> = model
            .vertices
            .iter()
            .zip(points)
            .map(|(v, p)| {
                let bone = if v.weight < 0.5 {
                    model
                        .parent_of(usize::from(v.bone))
                        .map_or(v.bone, |a| a as u8)
                } else {
                    v.bone
                };
                project(view.camera.eye(p), &rect, &view.lens).map(|q| (q, (rig.region)(bone)))
            })
            .collect();
        let mut pixels = vec![None; W * H];
        let mut depth = vec![0.; W * H];
        let mut base = 0;
        let mut face = 0;
        for g in &model.groups {
            let end = face + usize::from(g.faces);
            let named = model
                .mesh_names
                .get(usize::from(g.mesh))
                .map(Vec::as_slice)
                .unwrap_or_default();
            if !named.eq_ignore_ascii_case(b"cloakShape")
                && !named.eq_ignore_ascii_case(b"HairShape")
            {
                for f in model.faces.get(face..end).unwrap_or_default() {
                    let [Some(a), Some(b), Some(c)] =
                        f.map(|n| verts.get(base + usize::from(n)).copied().flatten())
                    else {
                        continue;
                    };
                    rasterize([a, b, c], &mut pixels, &mut depth);
                }
            }
            base += usize::from(g.vertices);
            face = end;
        }
        // A tail and a hunched back distort the bounding box. Attach the
        // heart target to a projected chest joint, then snap to visible skin.
        let anchor = bones
            .get(rig.chest)
            .and_then(|b| project(view.camera.eye(object.apply(b.t)), &rect, &view.lens))
            .map(|p| (p.x.round() as i32, p.y.round() as i32));
        self.encode(kind, &mut pixels, anchor);
    }

    // Vitals are aiming points inside visible head and torso pixels. Snap
    // them to flesh even if the center of the bounds falls in empty space.
    fn encode(&mut self, kind: Kind, pixels: &mut [Option<Location>], chest: Option<Point>) {
        self.vitals.clear();
        self.edges.clear();
        self.spans.clear();
        let rat = matches!(
            kind,
            Kind::Rat
                | Kind::Leader
                | Kind::Resident(Resident::Hellhound | Resident::Wolf | Resident::Alligator)
        );
        for (area, vital, fx, fy, radius) in [
            (
                Location::Head,
                Location::Eye,
                if matches!(kind, Kind::Captain | Kind::Szlachta) {
                    0.58
                } else {
                    0.51
                },
                if rat { 0.52 } else { 0.39 },
                9,
            ),
            (
                Location::Body,
                Location::Heart,
                0.44,
                if rat { 0.5 } else { 0.35 },
                12,
            ),
        ] {
            let mut bounds = [W, H, 0, 0];
            let mut pts = vec![];
            for (p, &spot) in pixels.iter().enumerate() {
                if spot != Some(area) {
                    continue;
                }
                let (x, y) = (p % W, p / W);
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x);
                bounds[3] = bounds[3].max(y);
                pts.push((x as i32, y as i32));
            }
            if pts.is_empty() {
                continue;
            }
            let [x0, y0, x1, y1] = bounds;
            let tx = x0 as i32 + ((x1 - x0) as f32 * fx) as i32;
            let ty = y0 as i32 + ((y1 - y0) as f32 * fy) as i32;
            let (tx, ty) = if vital == Location::Heart {
                chest.unwrap_or((tx, ty))
            } else {
                (tx, ty)
            };
            let Some(&(mx, my)) = pts
                .iter()
                .min_by_key(|&&(x, y)| (x - tx).pow(2) + (y - ty).pow(2))
            else {
                continue;
            };
            self.vitals.push(((AREA[0] + mx, AREA[1] + my), vital));
            // Preserve clickable head pixels even when the head occupies only
            // a few pixels of a very large body.
            let radius = radius.min(((pts.len() as f32 * 0.11).sqrt() as i32).max(1));
            for (x, y) in pts {
                if (x - mx).pow(2) + (y - my).pow(2) <= radius * radius {
                    pixels[y as usize * W + x as usize] = Some(vital);
                }
            }
        }
        for y in 0..H {
            let mut x = 0;
            while x < W {
                let Some(part) = pixels[y * W + x] else {
                    x += 1;
                    continue;
                };
                let start = x;
                while x < W && pixels[y * W + x] == Some(part) {
                    let i = y * W + x;
                    if x == start
                        || x + 1 == W
                        || pixels[i + 1] != Some(part)
                        || y == 0
                        || y + 1 == H
                        || pixels[i - W] != Some(part)
                        || pixels[i + W] != Some(part)
                    {
                        self.edges
                            .push(((AREA[0] + x as i32, AREA[1] + y as i32), part));
                    }
                    x += 1;
                }
                self.spans.push((
                    [
                        AREA[0] + start as i32,
                        AREA[1] + y as i32,
                        (x - start) as i32,
                        1,
                    ],
                    part,
                ));
            }
        }
    }

    pub(super) fn draw(
        &self,
        c: &mut Canvas,
        mode: Delivery,
        selected: Location,
        gap: bool,
        foe: Fighter,
        row: Option<Location>,
    ) -> Option<Location> {
        c.zone(AREA, Action::TurnModel);
        c.figure(AREA);
        let mut hover = row;
        for &(r, part) in &self.spans {
            let cmd = Action::AimPart(Attack::called(
                mode,
                part,
                gap && part.armor_rating(foe) > 0,
            ));
            if c.zone(r, cmd) {
                hover = Some(part);
            }
        }
        let lit = hover.unwrap_or(selected);
        for &(r, part) in &self.spans {
            let guard = part.armor_rating(foe) > 0;
            let tint = match (lit == part, guard, gap) {
                (true, true, true) => 0x53d44941,
                (true, true, false) => 0x57ffb43c,
                (true, false, _) => 0x4837e9c6,
                (false, true, _) => 0x39e9a549,
                _ => continue,
            };
            c.rect(r, tint);
        }
        for &((x, y), part) in &self.edges {
            if part == lit {
                c.rect(
                    [x, y, 1, 1],
                    if gap && part.armor_rating(foe) > 0 {
                        0xfffe9670
                    } else {
                        MINT
                    },
                );
            } else if part.armor_rating(foe) > 0 {
                c.rect([x, y, 1, 1], 0xb0ebb565);
            }
        }
        for &((x, y), vital) in &self.vitals {
            let color = if vital == lit {
                MINT
            } else if vital.armor_rating(foe) > 0 {
                AMBER
            } else {
                IVORY
            };
            c.ring(x, y, 7, INK);
            c.ring(x, y, 6, color);
            c.diamond(x, y, 3, INK);
            c.diamond(x, y, 2, color);
        }
        let [x, y, w, h] = AREA;
        c.border(AREA, RIM);
        for (a, b, dx, dy) in [
            (x, y, 1, 1),
            (x + w - 1, y, -1, 1),
            (x, y + h - 1, 1, -1),
            (x + w - 1, y + h - 1, -1, -1),
        ] {
            c.line((a + dx * 18, b), (a, b + dy * 18), RIM);
            c.diamond(a + dx * 5, b + dy * 5, 3, SILVER);
            c.diamond(a + dx * 5, b + dy * 5, 2, INK);
        }
        hover
    }

    pub(in crate::gate) fn point(&self, part: Location) -> Option<Point> {
        let r = self
            .spans
            .iter()
            .filter(|(_, l)| *l == part)
            .max_by_key(|(r, _)| r[2])?
            .0;
        Some((r[0] + r[2] / 2, r[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene3d::{Lamps, equipped_view};
    use vtm_formats::nms::MotionSet;
    use vtm_game::anim::pose::HeadSpan;
    // The camera leaves this much room above and below the point where a helmet sits. The whole campaign has
    // crowns of 1 to 28 and chins of 4 to 19.
    fn has_a_plain_head(model: &Nod, set: &MotionSet) -> bool {
        HeadSpan::of(model, set)
            .is_some_and(|s| (0.0..=30.0).contains(&s.crown) && (3.0..=20.0).contains(&s.chin))
    }
    // Test the *rendered* hit mask against each distinct shipped body, using
    // the same stand animation as the party portrait and target preview.
    #[test]
    #[ignore = "uses the local game archives"]
    fn campaign_poses_have_visible_anatomy() {
        use crate::game::InstallClips;
        use vtm_game::{
            anim::{
                clip::{ClipLibrary, load_model, load_motion_set},
                motion,
                pose::clip_pose,
            },
            world::orient::matrix_of_euler,
        };
        let root = std::env::var_os("VTM_DATA").unwrap();
        let path = std::path::Path::new(&root);
        let mut install = Install::open(path).unwrap();
        let source = Install::open(path).unwrap();
        let mut clips = ClipLibrary::new(InstallClips::new(source.fs, source.res));
        let mut seen = std::collections::BTreeSet::new();
        let mut failures = Vec::new();
        for i in (0..115).filter(|&i| chronicle::population(i) > 0) {
            let (level, src) = chronicle::scene(i);
            let world = install
                .chronicle_location(
                    level.as_bytes(),
                    (!src.is_empty()).then_some(src.as_bytes()),
                    0,
                    b"christof",
                )
                .unwrap();
            for (k, t) in world.things.iter().enumerate() {
                let Some(kind) = chronicle::occupant(i, k) else {
                    continue;
                };
                let (Some(file), Some(motion_set)) = (&t.model, &t.motion_set) else {
                    continue;
                };
                if !seen.insert((file.clone(), motion_set.clone())) {
                    continue;
                }
                let model = load_model(&install.fs, &install.res, file).unwrap();
                let set = load_motion_set(&install.fs, &install.res, motion_set).unwrap();
                let motion =
                    motion::standard_motion(&set, &motion::StandardInputs::default()).unwrap();
                let clip = clips.get(&set.run(motion, false)[0].clip_name()).unwrap();
                let pose = clip_pose(&clip.nad, 0., model.bones.len());
                let mut missing = Location::ALL.to_vec();
                if matches!(kind, Kind::Resident(Resident::Cobra | Resident::Viper)) {
                    missing
                        .retain(|p| !matches!(p, Location::Arm | Location::Hand | Location::Leg));
                }
                let mut mask = BodyMap::default();
                for yaw in [-16., 26., -55., 74., 141.] {
                    let turn = matrix_of_euler([0., 0., yaw]);
                    let mut view =
                        equipped_view(&model, Some(&pose), &turn, 0, None, &[], Lamps::Body);
                    mask.yaw = yaw;
                    mask.project(kind, &model, &pose, &turn, true, &mut view);
                    missing.retain(|p| mask.point(*p).is_none());
                    if missing.is_empty() {
                        break;
                    }
                }
                let turn = matrix_of_euler([0., 0., -18.]);
                // The horns of the collar tower over Virstania, a crest over Ahzra.
                let face = !kind.speaks() || {
                    let head = crate::gate::portrait::head_bone(&model, &set);
                    speaker(&model, &pose, &turn, head).is_some_and(|seat| {
                        let p = picture(&model, &pose, &turn, head as usize, &seat);
                        p.crown <= 16.
                            && p.light >= 100.
                            && has_a_plain_head(&model, &set)
                            && p.mouth.is_none_or(|[x, y]| {
                                (25.0..=75.).contains(&x) && (40.0..=78.).contains(&y)
                            })
                    })
                };
                if !missing.is_empty() || !face || bust(kind, &model, &pose, &turn).is_none() {
                    failures.push(format!(
                        "{} {:?} {:?} face {face}",
                        String::from_utf8_lossy(file),
                        kind,
                        missing
                    ));
                }
            }
        }
        assert!(
            seen.len() >= 54 && failures.is_empty(),
            "{} poses / {failures:?}",
            seen.len()
        );
    }
    // The lens and the portraits go around those whose face looks over the back of the model.
    #[test]
    #[ignore = "uses the local game archives"]
    fn one_man_was_built_backwards() {
        use vtm_game::anim::{
            clip::{load_model, load_motion_set},
            gaze::built_backwards,
        };
        let root = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&root)).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        let mut found = std::collections::BTreeSet::new();
        for i in 0..115 {
            let (level, src) = chronicle::scene(i);
            let Ok(world) = install.chronicle_location(
                level.as_bytes(),
                (!src.is_empty()).then_some(src.as_bytes()),
                0,
                b"christof",
            ) else {
                continue;
            };
            for t in &world.things {
                let (Some(file), Some(motion_set)) = (&t.model, &t.motion_set) else {
                    continue;
                };
                if !seen.insert((file.clone(), motion_set.clone())) {
                    continue;
                }
                let model = load_model(&install.fs, &install.res, file).unwrap();
                let set = load_motion_set(&install.fs, &install.res, motion_set).unwrap();
                if built_backwards(&model, &set) {
                    found.insert(String::from_utf8_lossy(file).to_ascii_lowercase());
                }
            }
        }
        assert!(seen.len() > 150, "{}", seen.len());
        assert_eq!(Vec::from_iter(found), ["devnull.nod"]);
    }
    // The camera of the scenes and the portraits look for the head of whoever speaks.
    #[test]
    #[ignore = "uses the local game archives"]
    fn whoever_speaks_has_a_head_to_show() {
        use crate::game::InstallClips;
        use vtm_formats::nms::attach_id;
        use vtm_game::{
            anim::{
                clip::{ClipLibrary, load_model, load_motion_set},
                motion,
                pose::{Affine, attachment_point, bare_face, clip_pose},
            },
            rpg::conversation::MOTION_TALK,
            world::orient::matrix_of_euler,
        };
        let root = std::env::var_os("VTM_DATA").unwrap();
        let path = std::path::Path::new(&root);
        let mut install = Install::open(path).unwrap();
        let source = Install::open(path).unwrap();
        let mut clips = ClipLibrary::new(InstallClips::new(source.fs, source.res));
        let mut seen = std::collections::BTreeSet::new();
        let mut failures = Vec::new();
        let mut asleep = Vec::new();
        // Luther lies on his bed, and the others have a list with a talk motion but never a line.
        let without = ["LutherBlack", "whettingWheel", "ottoVan", "EmeliaGerardCat"];
        for i in 0..115 {
            let (level, src) = chronicle::scene(i);
            let Ok(world) = install.chronicle_location(
                level.as_bytes(),
                (!src.is_empty()).then_some(src.as_bytes()),
                0,
                b"christof",
            ) else {
                continue;
            };
            for (k, t) in world.things.iter().enumerate() {
                let (Some(file), Some(motion_set)) = (&t.model, &t.motion_set) else {
                    continue;
                };
                if !seen.insert((file.clone(), motion_set.clone())) {
                    continue;
                }
                let model = load_model(&install.fs, &install.res, file).unwrap();
                let set = load_motion_set(&install.fs, &install.res, motion_set).unwrap();
                let talk = MOTION_TALK as u16;
                // Anezka's faces in the wall have a motion of their own for it.
                let wall = file.to_ascii_lowercase().starts_with(b"anezkahead");
                if set.run(talk, false).is_empty() && !wall {
                    continue;
                }
                let stand = motion::standard_motion(&set, &motion::StandardInputs::default());
                let Some(clip) = stand
                    .into_iter()
                    .chain([talk])
                    .find_map(|m| clips.get(&set.run(m, false).first()?.clip_name()).ok())
                else {
                    failures.push(format!(
                        "{i} {k} {}: no pose",
                        String::from_utf8_lossy(file)
                    ));
                    continue;
                };
                let pose = clip_pose(&clip.nad, 0., model.bones.len());
                let head = crate::gate::portrait::head_bone(&model, &set);
                let turn = matrix_of_euler([0., 0., -18.]);
                let seat = speaker(&model, &pose, &turn, head);
                let face = seat.is_some();
                let whole = Affine {
                    r: std::array::from_fn(|r| {
                        std::array::from_fn(|c| f64::from(u8::from(r == c)))
                    }),
                    t: [0.; 3],
                };
                let bones = bone_world(&model, &pose);
                let top =
                    attach_id(b"Helmet").and_then(|id| attachment_point(&set, id, &bones, &whole));
                let fine = match wall {
                    true => bare_face(&model, &set, &pose).is_some(),
                    false => top.is_some_and(|p| (18.0..=235.).contains(&p[2])),
                };
                let name = String::from_utf8_lossy(file).to_ascii_lowercase();
                if !wall && risen(&model, &pose, head).is_some() {
                    asleep.push(name.clone());
                } else if let Some(seat) = seat {
                    let p = picture(&model, &pose, &turn, head as usize, &seat);
                    let span = HeadSpan::of(&model, &set);
                    // The horns of the collar tower over Virstania.
                    let crown = name.starts_with("virstania") || (-1.0..=16.).contains(&p.crown);
                    let mouth = p.mouth.is_none_or(|[x, y]| {
                        (25.0..=75.).contains(&x) && y <= 78. && y - p.crown.max(0.) >= 40.
                    });
                    // Nobody ever talks to Orvus while he is a bat.
                    let lit = p.light >= 100. || name.starts_with("batorvus");
                    let plain = wall || has_a_plain_head(&model, &set);
                    if !crown || !mouth || !lit || !plain {
                        failures.push(format!("{i} {k} {name}: {p:.0?} {span:?}"));
                    }
                }
                let known = without
                    .iter()
                    .any(|w| name.starts_with(&w.to_ascii_lowercase()));
                if (!face || !fine) && !known {
                    failures.push(format!(
                        "{i} {k} {}: {} bones, head {head}, face {face}, top {top:.0?}",
                        String::from_utf8_lossy(file),
                        model.bones.len(),
                    ));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} models\n{}",
            seen.len(),
            failures.join("\n")
        );
        asleep.sort();
        asleep.dedup();
        assert_eq!(
            asleep,
            ["civ02beggar.nod", "lutherblack.nod"],
            "nobody else lies down"
        );
    }
    /// Where the crown and the mouth of a portrait are, in hundredths of the picture, and how much light of
    /// 255 there is on the face.
    #[derive(Debug)]
    struct Picture {
        crown: f64,
        mouth: Option<[f64; 2]>,
        light: f64,
    }
    /// The mean light on what the middle of a portrait shows.
    fn light(view: &MenuView, rect: &CameraRect) -> f64 {
        let mut near = [[(0., 0.); 40]; 55];
        let span = |ends: [f64; 3], first: usize, count: usize| {
            let low = ends.into_iter().fold(f64::INFINITY, f64::min).floor() as usize;
            let high = ends.into_iter().fold(0., f64::max).ceil() as usize;
            low.saturating_sub(first)..high.saturating_sub(first).min(count)
        };
        for g in &view.groups {
            for shape in view.arena.polygons(g.polygons) {
                let corners: Option<Vec<_>> = (shape.iter())
                    .map(|v| {
                        let of = |shift: u32| f64::from(v.diffuse >> shift & 255);
                        let luma = of(16) * 0.2126 + of(8) * 0.7152 + of(0) * 0.0722;
                        Some((project(view.camera.eye(v.pos), rect, &view.lens)?, luma))
                    })
                    .collect();
                let Some(corners) = corners else { continue };
                for k in 1..corners.len().saturating_sub(1) {
                    let [(a, la), (b, lb), (c, lc)] = [0, k, k + 1].map(|i| corners[i]);
                    let area = edge(a, b, c.x, c.y);
                    if area.abs() < 1e-6 {
                        continue;
                    }
                    for (row, line) in near.iter_mut().enumerate() {
                        if !span([a.y, b.y, c.y], 25, 55).contains(&row) {
                            continue;
                        }
                        for column in span([a.x, b.x, c.x], 30, 40) {
                            let (x, y) = (column as f64 + 30.5, row as f64 + 25.5);
                            let (u, v) = (edge(b, c, x, y) / area, edge(c, a, x, y) / area);
                            let w = 1. - u - v;
                            let depth = u * a.rhw + v * b.rhw + w * c.rhw;
                            if u.min(v).min(w) >= -1e-6 && depth > line[column].0 {
                                line[column] = (depth, u * la + v * lb + w * lc);
                            }
                        }
                    }
                }
            }
        }
        let seen = near.as_flattened().iter().filter(|p| p.0 > 0.);
        seen.clone().map(|p| p.1).sum::<f64>() / seen.count().max(1) as f64
    }
    fn picture(
        model: &Nod,
        pose: &[BonePose],
        turn: &[[f32; 3]; 3],
        head: usize,
        seat: &Sitting,
    ) -> Picture {
        let lamps = Lamps::Face(seat.face);
        let mut view = equipped_view(model, Some(pose), turn, 0, None, &[], lamps);
        view.camera.pos = seat.camera;
        let rect = CameraRect::from_size(0, 0, 100, 100);
        let object = Affine {
            r: turn.map(|row| row.map(f64::from)),
            t: [0.; 3],
        };
        let skin = skin_transforms(model, &bone_world(model, pose), &object);
        let (mut crown, mut teeth) = (f64::INFINITY, Vec::new());
        for (v, part) in head_corners(model, head) {
            let p = place_vertex(model, Some(&skin), &object, v).0;
            let Some(p) = project(view.camera.eye(p), &rect, &view.lens) else {
                continue;
            };
            crown = crown.min(p.y);
            if part == HeadPart::Mouth {
                teeth.push([p.x, p.y]);
            }
        }
        let n = teeth.len() as f64;
        let mouth = (n > 0.).then(|| [0, 1].map(|i| teeth.iter().map(|p| p[i]).sum::<f64>() / n));
        Picture {
            crown,
            mouth,
            light: light(&view, &rect),
        }
    }
    fn triangle(z: f64, part: Location) -> [(Vertex, Location); 3] {
        [(8., 8.), (8., 51.), (55., 30.)].map(|(x, y)| {
            (
                Vertex {
                    x,
                    y,
                    z,
                    rhw: 1. / z,
                },
                part,
            )
        })
    }
    #[test]
    fn who_lies_is_stood_up_for_a_portrait() {
        assert_eq!(lying([0., 10., 90.], 70.), None, "standing");
        assert_eq!(lying([20., 0., 30.], 12.), None, "bent");
        assert_eq!(lying([1., 38., 14.], 74.), None, "stooping");
        for up in [[90., 0., 0.], [-40., 60., 5.], [0., -80., -3.]] {
            let r = lying(up, 12.).unwrap();
            let to = |v: [f64; 3]| r.map(|row| (0..3).map(|i| row[i] * v[i]).sum::<f64>());
            let long = up.iter().map(|v| v * v).sum::<f64>().sqrt();
            let head = to(up);
            assert!(
                (head[2] - long).abs() < 1e-6 && head[1].abs() < 1e-6,
                "{head:?}"
            );
            assert!(
                to([0., 0., 1.])[1] > 0.9,
                "the face looks out of the picture"
            );
            let [a, b, c] = r;
            let turned = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
            assert!((turned - 1.).abs() < 1e-6, "turned and not mirrored");
        }
    }
    #[test]
    fn nearest_surface_wins_regardless_of_draw_order() {
        for reverse in [true, false] {
            let mut pixels = vec![None; W * H];
            let mut depth = vec![0.; W * H];
            let mut tris = [triangle(3., Location::Arm), triangle(6., Location::Body)];
            if reverse {
                tris.reverse();
            }
            for tri in tris {
                rasterize(tri, &mut pixels, &mut depth);
            }
            assert_eq!(pixels[30 * W + 25], Some(Location::Arm));
            assert_eq!(pixels[5 * W + 9], None);
        }
    }
}
