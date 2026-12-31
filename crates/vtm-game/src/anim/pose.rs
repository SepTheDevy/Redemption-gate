//! Poses: the Euler pose of a clip at a frame, the cross-fade blend, bone world and skin transforms, and
//! attachment points.

use vtm_formats::nad::{Nad, Track};
use vtm_formats::nms::{MotionSet, attach_id};
use vtm_formats::nod::{Mat34, Nod, Vertex};

/// One bone of an Euler pose: rotation angles (x, y, z) in degrees and the offset added to the rest translation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BonePose {
    pub rotation: [f32; 3],
    pub offset: [f32; 3],
}

/// The index of the key a track uses at frame f: the last key whose frame is ≤ f, the first key when
/// f is before all keys. `None` for a track without keys.
pub fn key_index(track: &Track, f: f32) -> Option<usize> {
    if track.keys.is_empty() {
        return None;
    }
    Some(track.keys.iter().rposition(|k| k.frame <= f).unwrap_or(0))
}

/// The value of a track at frame f in double precision: the key value when f equals the key's frame
/// exactly, otherwise value + s·c1 + s²·c2 + s³·c3 with s = (f − frame)·scale (also after the last key).
pub fn track_value(track: &Track, f: f32) -> [f64; 3] {
    let Some(i) = key_index(track, f) else {
        return [0.0; 3];
    };
    let k = &track.keys[i];
    if f == k.frame {
        return k.value.map(f64::from);
    }
    let s = (f64::from(f) - f64::from(k.frame)) * f64::from(k.scale);
    std::array::from_fn(|c| {
        f64::from(k.value[c])
            + s * (f64::from(k.c1[c]) + s * (f64::from(k.c2[c]) + s * f64::from(k.c3[c])))
    })
}

/// The pose of a clip at frame f for a model of `bones` bones: every bone starts at zero; each track whose
/// bone index is below the bone count adds its value to the rotation (type 0) or the offset (other types).
pub fn clip_pose(nad: &Nad, f: f32, bones: usize) -> Vec<BonePose> {
    let mut out = Vec::new();
    clip_pose_into(nad, f, bones, &mut out);
    out
}

thread_local! {
    /// The sums of [`clip_pose_into`], kept between calls (performance phase 1c).
    static POSE_SUMS: std::cell::RefCell<Vec<([f64; 3], [f64; 3])>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// [`clip_pose`] into `out` (its old contents replaced, its capacity kept).
pub fn clip_pose_into(nad: &Nad, f: f32, bones: usize, out: &mut Vec<BonePose>) {
    POSE_SUMS.with(|acc| {
        let mut acc = acc.borrow_mut();
        acc.clear();
        acc.resize(bones, ([0f64; 3], [0f64; 3]));
        for t in &nad.tracks {
            let Some(b) = acc.get_mut(t.bone as usize) else {
                continue;
            };
            let v = track_value(t, f);
            let dst = if t.is_rotation() { &mut b.0 } else { &mut b.1 };
            for c in 0..3 {
                dst[c] += v[c];
            }
        }
        out.clear();
        out.extend(acc.iter().map(|&(r, o)| BonePose {
            rotation: r.map(|x| x as f32),
            offset: o.map(|x| x as f32),
        }));
    });
}

/// The cross-fade blend of §6.1: every component c becomes c + (c_src − c)·w; with `keep_root` the root bone's
/// angles are left out (its offset is still blended).
pub fn blend(pose: &mut [BonePose], source: &[BonePose], w: f32, keep_root: bool) {
    let w = f64::from(w);
    let mix = |c: f32, s: f32| (f64::from(c) + (f64::from(s) - f64::from(c)) * w) as f32;
    for (i, (b, s)) in pose.iter_mut().zip(source).enumerate() {
        if !(keep_root && i == 0) {
            for c in 0..3 {
                b.rotation[c] = mix(b.rotation[c], s.rotation[c]);
            }
        }
        for c in 0..3 {
            b.offset[c] = mix(b.offset[c], s.offset[c]);
        }
    }
}

/// [`blend`] along the shortest turn of every bone. The angles of two very different clips may name nearly the same
/// direction with other numbers, and a slow fade would show the detour.
pub fn blend_soft(pose: &mut [BonePose], source: &[BonePose], w: f32, keep_root: bool) {
    let k = f64::from(w);
    for (i, (b, s)) in pose.iter_mut().zip(source).enumerate() {
        if !(keep_root && i == 0) && b.rotation != s.rotation {
            let a = quaternion(&Affine::from_euler(b.rotation, [0.0; 3]).r);
            let c = quaternion(&Affine::from_euler(s.rotation, [0.0; 3]).r);
            let near = a.iter().zip(&c).map(|(x, y)| x * y).sum::<f64>() >= 0.0;
            let k2 = if near { k } else { -k };
            let q: [f64; 4] = std::array::from_fn(|n| a[n] * (1.0 - k) + c[n] * k2);
            b.rotation = euler(&rotation(q));
        }
        for c in 0..3 {
            b.offset[c] += (s.offset[c] - b.offset[c]) * w;
        }
    }
}

/// The unit quaternion (x, y, z, w) of a rotation matrix.
fn quaternion(m: &[[f64; 3]; 3]) -> [f64; 4] {
    let trace = m[0][0] + m[1][1] + m[2][2];
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        return [
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
            s / 4.0,
        ];
    }
    let i = (0..3).fold(0, |a, b| if m[b][b] > m[a][a] { b } else { a });
    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
    let s = (1.0 + m[i][i] - m[j][j] - m[k][k]).max(1e-12).sqrt() * 2.0;
    let mut q = [0.0; 4];
    q[i] = s / 4.0;
    q[j] = (m[j][i] + m[i][j]) / s;
    q[k] = (m[k][i] + m[i][k]) / s;
    q[3] = (m[k][j] - m[j][k]) / s;
    q
}

/// The matrix of a quaternion of any length.
fn rotation(q: [f64; 4]) -> [[f64; 3]; 3] {
    let long = q.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    let [x, y, z, w] = q.map(|v| v / long);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// The angles in degrees that [`Affine::from_euler`] turns into this rotation matrix.
pub fn euler(m: &[[f64; 3]; 3]) -> [f32; 3] {
    let s = (-m[2][0]).clamp(-1.0, 1.0);
    let (x, z) = if s.abs() > 0.999_999 {
        // Straight up or down two of the angles are the same turn.
        ((-m[1][2] * s.signum()).atan2(m[1][1]), 0.0)
    } else {
        (m[2][1].atan2(m[2][2]), m[1][0].atan2(m[0][0]))
    };
    [x, s.asin(), z].map(|a| a.to_degrees() as f32)
}

/// An angle in degrees mapped to its equivalent in (−180, 180].
pub fn normalise_angle(a: f32) -> f32 {
    if !a.is_finite() {
        return a;
    }
    let mut x = f64::from(a) % 360.0;
    if x <= -180.0 {
        x += 360.0;
    } else if x > 180.0 {
        x -= 360.0;
    }
    x as f32
}

/// A rigid transform in double precision: a rotation matrix (row-major, acting on column vectors) and a translation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub r: [[f64; 3]; 3],
    pub t: [f64; 3],
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    /// The rotation R = Rz(z)·Ry(y)·Rx(x) of Euler angles in degrees with translation `t`, built
    /// from the game's table sine and cosine (`animation` §6.2 rev 14, `nad` §6.1 rev 2: `camera`
    /// §2.1, the sine and cosine of one angle not an exact pair), each element a single.
    pub fn from_euler(deg: [f32; 3], t: [f64; 3]) -> Affine {
        let [(sx, cx), (sy, cy), (sz, cz)] = deg.map(|a| {
            let (s, c) = crate::camera::trig::sin_cos(a);
            (f64::from(s), f64::from(c))
        });
        let e = |v: f64| f64::from(v as f32);
        Affine {
            r: [
                [
                    e(cz * cy),
                    e(cz * sy * sx - sz * cx),
                    e(cz * sy * cx + sz * sx),
                ],
                [
                    e(sz * cy),
                    e(sz * sy * sx + cz * cx),
                    e(sz * sy * cx - cz * sx),
                ],
                [e(-sy), e(cy * sx), e(cy * cx)],
            ],
            t,
        }
    }

    /// From a stored 3x4 matrix.
    pub fn from_mat34(m: &Mat34) -> Affine {
        let c = |j: usize, i: usize| f64::from(m[3 * j + i]);
        Affine {
            r: std::array::from_fn(|i| std::array::from_fn(|j| c(j, i))),
            t: std::array::from_fn(|i| f64::from(m[9 + i])),
        }
    }

    /// To the stored 3x4 layout.
    pub fn to_mat34(&self) -> Mat34 {
        let mut m = [0f32; 12];
        for j in 0..3 {
            for i in 0..3 {
                m[3 * j + i] = self.r[i][j] as f32;
            }
        }
        for i in 0..3 {
            m[9 + i] = self.t[i] as f32;
        }
        m
    }

    /// `self · other` (other applied first).
    pub fn mul(&self, o: &Affine) -> Affine {
        let mut r = [[0f64; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| self.r[i][k] * o.r[k][j]).sum();
            }
        }
        Affine {
            r,
            t: self.apply(o.t),
        }
    }

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| (0..3).map(|k| self.r[i][k] * p[k]).sum::<f64>() + self.t[i])
    }
}

/// The world transforms of a model's bones for a pose: bone i has the local transform (R(r_i), rest
/// translation_i + o_i) and the world transform parent world × local (the root, and a bone whose parent index is not
/// below the bone count, use the local one). Bones beyond the pose use zero rotation and offset (sub-models take the
/// main model's bone i, §6.2).
pub fn bone_world(nod: &Nod, pose: &[BonePose]) -> Vec<Affine> {
    let mut out = Vec::new();
    bone_world_into(nod, pose, &mut BoneScratch::default(), &mut out);
    out
}

/// The working lists of [`bone_world_into`], kept between calls (performance phase 1c).
#[derive(Clone, Debug, Default)]
pub struct BoneScratch {
    local: Vec<Affine>,
    world: Vec<Option<Affine>>,
}

/// [`bone_world`] into `out` (its old contents replaced, its capacity kept).
pub fn bone_world_into(nod: &Nod, pose: &[BonePose], s: &mut BoneScratch, out: &mut Vec<Affine>) {
    let n = nod.bones.len();
    s.local.clear();
    s.local.extend((0..n).map(|i| {
        let p = pose.get(i).copied().unwrap_or_default();
        let rest = nod.bones[i].rest_translation;
        Affine::from_euler(
            p.rotation,
            std::array::from_fn(|c| f64::from(rest[c]) + f64::from(p.offset[c])),
        )
    }));
    s.world.clear();
    s.world.resize(n, None);
    for i in 0..n {
        resolve(nod, &s.local, &mut s.world, i, 0);
    }
    out.clear();
    out.extend(s.world.iter().map(|w| w.unwrap_or(Affine::IDENTITY)));
}

fn resolve(
    nod: &Nod,
    local: &[Affine],
    world: &mut [Option<Affine>],
    i: usize,
    depth: usize,
) -> Affine {
    if let Some(w) = world[i] {
        return w;
    }
    let w = match nod.parent_of(i) {
        // A cycle (not in shipped data) is cut at the bone count.
        Some(p) if depth < local.len() => resolve(nod, local, world, p, depth + 1).mul(&local[i]),
        _ => local[i],
    };
    world[i] = Some(w);
    w
}

/// The skin transforms: object × world_i × inverse rest_i.
pub fn skin_transforms(nod: &Nod, world: &[Affine], object: &Affine) -> Vec<Affine> {
    let mut out = Vec::new();
    skin_transforms_into(nod, world, object, &mut out);
    out
}

/// [`skin_transforms`] into `out` (its old contents replaced, its capacity kept).
pub fn skin_transforms_into(nod: &Nod, world: &[Affine], object: &Affine, out: &mut Vec<Affine>) {
    out.clear();
    out.extend(
        world
            .iter()
            .zip(&nod.bones)
            .map(|(w, b)| object.mul(w).mul(&Affine::from_mat34(&b.inverse_rest))),
    );
}

/// The skin transforms of a model part posed by the model it belongs to (§6.2 "Sub-models": the wielded weapon, the
/// worn shield, the body variant and the hands variant of `conversation` §2.4): bone i of the part takes the
/// **world transform** of the main model's bone i (`main_world`, from [`bone_world`] of the main model), applied after
/// the part's own inverse rest transform of bone i. The part's own rest translations play no part: a part file's root
/// rest translation may differ from the body's (`christof_F.nod` (0.026, 0, 78.45) against `christof.nod`
/// (2.21, −0.08, 75.59); `broadsword_0.nod` and `scythe_0.nod` 7.68 lower), and the goldens draw such a part on the
/// body's bones (O: m8-christof, `devstream/conv_choice_640x480` the `christof_F.nod` wrist vertices on the body's
/// wrist vertices within 10⁻⁴ pixels in every conversation frame; `devstream/feed_640x480` the `scythe_0.nod` bone 25
/// on the wielder's bone 23 within 10⁻⁴ units). Rev 18: a part with more bones than the main model is posed
/// too, its extra bones by the main model's root bone (the implementation-defined pose §6.2 recommends; no shipped
/// sub-model has more bones than its wearer). `None` only without a main bone.
pub fn part_skin_transforms(
    part: &Nod,
    main_world: &[Affine],
    object: &Affine,
) -> Option<Vec<Affine>> {
    let mut out = Vec::new();
    part_skin_transforms_into(part, main_world, object, &mut Vec::new(), &mut out).then_some(out)
}

/// [`part_skin_transforms`] into `out` (its old contents replaced, its capacity kept; `world` a working list);
/// `false` for `None`.
pub fn part_skin_transforms_into(
    part: &Nod,
    main_world: &[Affine],
    object: &Affine,
    world: &mut Vec<Affine>,
    out: &mut Vec<Affine>,
) -> bool {
    let n = part.bones.len();
    if n <= main_world.len() {
        skin_transforms_into(part, &main_world[..n], object, out);
        return true;
    }
    let Some(&root) = main_world.first() else {
        out.clear();
        return false;
    };
    world.clear();
    world.extend_from_slice(main_world);
    world.resize(n, root);
    skin_transforms_into(part, world, object, out);
    true
}

/// The world position of attachment point `id`: the point's offset transformed by its bone's world
/// transform, then by the object transform. `None` when the set does not define the point or its bone is not in the
/// model.
pub fn attachment_point(
    set: &MotionSet,
    id: u8,
    world: &[Affine],
    object: &Affine,
) -> Option<[f64; 3]> {
    let a = set.attach.iter().find(|a| a.id == id)?;
    let w = world.get(usize::try_from(a.bone).ok()?)?;
    Some(object.apply(w.apply(a.offset.map(f64::from))))
}

/// Whether a bone is `head`, or hangs from it.
pub fn hangs_from(nod: &Nod, head: usize, bone: u8) -> bool {
    let mut at = Some(usize::from(bone));
    // No chain is longer than the number of bones.
    for _ in 0..=nod.bones.len() {
        match at {
            Some(b) if b == head => return true,
            Some(b) => at = nod.parent_of(b),
            None => break,
        }
    }
    false
}

/// What a corner of a head belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadPart {
    Skin,
    Hair,
    Mouth,
}

/// The corners of a head and of all that hangs from it. The name of a mesh tells what it is.
pub fn head_corners(nod: &Nod, head: usize) -> Vec<(&Vertex, HeadPart)> {
    let (mut all, mut corners) = (Vec::new(), nod.vertices.iter());
    for g in &nod.groups {
        let name = nod.mesh_names.get(usize::from(g.mesh));
        let name = name.map(|n| n.to_ascii_lowercase()).unwrap_or_default();
        let has = |word: &[u8]| name.windows(word.len()).any(|w| w == word);
        let part = if has(b"teeth") || has(b"mouth") {
            HeadPart::Mouth
        } else if has(b"hair") {
            HeadPart::Hair
        } else {
            HeadPart::Skin
        };
        let own = corners.by_ref().take(usize::from(g.vertices));
        all.extend(
            own.filter(|v| hangs_from(nod, head, v.bone))
                .map(|v| (v, part)),
        );
    }
    all
}

/// The bones of the head and the jaw where a head is all there is of somebody. Such a model marks a jaw and no place
/// for a helmet. Anezka's faces in the wall of memories hang on a stalk of flesh, far from their own place.
pub fn bare_head(nod: &Nod, set: &MotionSet) -> Option<[usize; 2]> {
    let of = |name: &[u8]| set.attach.iter().find(|a| Some(a.id) == attach_id(name));
    if of(b"Helmet").is_some() {
        return None;
    }
    let jaw = usize::try_from(of(b"Jaw")?.bone).ok()?;
    Some([nod.parent_of(jaw)?, jaw])
}

/// The point of such a head that a helmet marks for everybody else, in the space of the model: between the eyes, a
/// little under the middle.
pub fn bare_face(nod: &Nod, set: &MotionSet, pose: &[BonePose]) -> Option<[f64; 3]> {
    let [head, jaw] = bare_head(nod, set)?;
    let (mut low, mut top) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (v, _) in head_corners(nod, head) {
        for (i, p) in v.position.into_iter().enumerate() {
            low[i] = low[i].min(f64::from(p));
            top[i] = top[i].max(f64::from(p));
        }
    }
    if low[0] > top[0] {
        return None;
    }
    let rest = bone_world(nod, &[]);
    let (joint, mouth) = (rest.get(head)?.t, rest.get(jaw)?.t);
    let eyes = std::array::from_fn(|i| {
        let middle = (low[i] + top[i]) / 2.;
        middle + (mouth[i] - middle) * 0.22 - joint[i]
    });
    Some(bone_world(nod, pose).get(head)?.apply(eyes))
}

/// The height of a chin. It is close below the teeth. Where no mouth is made, the joint of the neck says how low it
/// can be. A beard or a collar that reaches deeper does not count.
pub fn chin_height(lowest: f64, teeth: f64, neck: f64) -> f64 {
    lowest.max(if teeth.is_finite() {
        teeth - 5.
    } else {
        neck - 9.
    })
}

/// How far a head reaches above and below its `Helmet` point, upright as the model was built. A crown or a hat that
/// is part of the model counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeadSpan {
    pub crown: f32,
    pub chin: f32,
}

impl HeadSpan {
    pub fn of(nod: &Nod, set: &MotionSet) -> Option<Self> {
        let of = |name: &[u8]| set.attach.iter().find(|a| Some(a.id) == attach_id(name));
        let helmet = of(b"Helmet")?;
        let head = usize::try_from(of(b"Head").unwrap_or(helmet).bone).ok()?;
        let bones = bone_world(nod, &[]);
        let point = attachment_point(set, helmet.id, &bones, &Affine::IDENTITY)?[2];
        let (mut top, mut low, mut teeth) = (f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY);
        for (v, part) in head_corners(nod, head) {
            let up = f64::from(v.position[2]);
            top = top.max(up);
            if part != HeadPart::Hair {
                low = low.min(up);
            }
            if part == HeadPart::Mouth {
                teeth = teeth.min(up);
            }
        }
        let low = if low.is_finite() {
            low
        } else {
            f64::NEG_INFINITY
        };
        let chin = chin_height(low, teeth, bones.get(head)?.t[2]);
        top.is_finite().then_some(Self {
            crown: (top - point) as f32,
            chin: (point - chin) as f32,
        })
    }
}

/// The pose of a blade trail: the world frame of the bone of attachment point `id`, taken
/// through the object transform, with no offset and no turn of its own (the point's offset is not applied). Its
/// translation is the trail's position and its rotation the trail's orientation. `None` as for
/// [`attachment_point`].
pub fn trail_frame(set: &MotionSet, id: u8, world: &[Affine], object: &Affine) -> Option<Affine> {
    let a = set.attach.iter().find(|a| a.id == id)?;
    let w = world.get(usize::try_from(a.bone).ok()?)?;
    Some(object.mul(w))
}
