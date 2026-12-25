//! Hit-test the same skinned NOD triangles that are drawn in the panel.
//! Cache the depth-tested regions while the camera and stand pose are fixed.
use super::*;
use crate::scene3d::{MenuView, place_vertex};
use render::world3d::projection::{CameraFrame, CameraRect, Vertex, project};
use vtm_formats::nod::Nod;
use vtm_game::anim::pose::{Affine, BonePose, bone_world, skin_transforms};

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
    let object = Affine {
        r: turn.map(|row| row.map(f64::from)),
        t: [0.; 3],
    };
    let skin = skin_transforms(model, &bone_world(model, pose), &object);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in model
        .vertices
        .iter()
        .filter(|v| (rig.region)(v.bone) == Location::Head)
    {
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
    // Test the *rendered* hit mask against each distinct shipped body, using
    // the same stand animation as the party portrait and target preview.
    #[test]
    #[ignore = "uses the local game archives"]
    fn campaign_poses_have_visible_anatomy() {
        use crate::{game::InstallClips, scene3d::equipped_view};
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
                    let mut view = equipped_view(&model, Some(&pose), &turn, 0, None, &[], true);
                    mask.yaw = yaw;
                    mask.project(kind, &model, &pose, &turn, true, &mut view);
                    missing.retain(|p| mask.point(*p).is_none());
                    if missing.is_empty() {
                        break;
                    }
                }
                if !missing.is_empty()
                    || bust(kind, &model, &pose, &matrix_of_euler([0., 0., -18.])).is_none()
                {
                    failures.push(format!(
                        "{} {:?} {:?}",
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
