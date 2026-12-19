//! The queued effects of a world frame: after the particles,
//! the walk-target marker, the lens-flare twinkles and the halos, in this order. Their geometry and colour rules are
//! `render::world3d::effects`; this module keeps their state across frames and makes their draws.
//!
//! The line of sight of twinkles and halos (rev 9): a ray from the camera eye, starting in the sector that contains
//! the camera, through the level surfaces (the collision line test of `movement` §5.1 / §5.3) and the collision
//! shapes of actors, players and props in every sector it reaches (`movement` §5.4; not the thing itself, not
//! `THING_FLAG_DISABLECOLLIDE` things); any hit blocks. The twinkle ray stops 4 units short of the thing, the halo ray
//! runs the full distance. The walk-target marker is started by the walk orders of the controlled character
//! ([`Queued::start_walk_marker`], rev 9 item 1).

use std::collections::HashMap;

use render::world3d::effects::{
    MAX_QUEUED, halo_colour, halo_fade, twinkle_look, twinkle_weight, walk_marker,
};
use render::world3d::particles::camera_square_corners;
use render::world3d::scene::WorldVertex;
use vtm_game::world::modifiers::find;

use crate::game::Running;

use super::{Class, GroupDraw};
use render::world3d::arena::FrameArena;

/// The material of the walk-target marker.
pub const WALK_MARKER_MATERIAL: &[u8] = b"walktarget";
/// The material of the lens-flare twinkles.
pub const TWINKLE_MATERIAL: &[u8] = b"lensflare_object";
/// Render flag 1 (`THING_RENDERFLAG_HALO`) and render flag 32 (twinkle; no `Codex` name).
pub const RENDER_HALO: i32 = 1;
pub const RENDER_TWINKLE: i32 = 32;
/// Template modifiers of a halo: the halo image (a material name), the halo half side (default 32)
/// and the halo colour r, g, b, a (default (255, 255, 255, 0)).
pub const HALO_IMAGE_ID: u32 = 96;
pub const HALO_HALF_SIDE_ID: u32 = 97;
pub const HALO_COLOUR_ID: u32 = 98;

/// The walk-target marker: the target point, the unit normal of its polygon and its age in real
/// seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkMarker {
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub age_s: f64,
}

/// The queued effects' state across the frames of a location.
#[derive(Default)]
pub struct Queued {
    /// The walk-target marker while it runs.
    pub walk_marker: Option<WalkMarker>,
    /// The fade value F of each halo thing (world order).
    pub halos: HashMap<usize, f64>,
}

impl Queued {
    /// A walk order of the controlled character starts the marker at its target point on its polygon (age 0).
    pub fn start_walk_marker(&mut self, point: [f64; 3], normal: [f64; 3]) {
        self.walk_marker = Some(WalkMarker {
            point,
            normal,
            age_s: 0.0,
        });
    }

    /// The walk ended, the action was cancelled, or control went to a member that stands still.
    pub fn end_walk_marker(&mut self) {
        self.walk_marker = None;
    }
}

fn f64v(a: [f32; 3]) -> [f64; 3] {
    a.map(f64::from)
}

/// The line of sight from the camera eye to thing `ti`, stopping `short` units before its position
/// (4 for a twinkle, 0 for a halo); `start` is the sector containing the camera.
fn sight(run: &Running, start: Option<u32>, eye: [f64; 3], ti: usize, short: f64) -> bool {
    use vtm_game::sim::collide::{Body, query::ray_body};
    use vtm_game::sim::walk::stub::ThingType;
    let pos = f64v(run.world.things[ti].position);
    let d = [pos[0] - eye[0], pos[1] - eye[1], pos[2] - eye[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l <= short || l == 0.0 {
        return true;
    }
    let Some(start) = start else {
        return true;
    };
    let u = d.map(|x| x / l);
    let length = l - short;
    let things = &run.sim.things;
    let gone = &run.gone;
    run.geo.sight_clear(start, eye, u, length, &mut |s| {
        things.iter().enumerate().any(|(k, m)| {
            k != ti
                && !gone.get(k).copied().unwrap_or(true)
                && m.sector == Some(s)
                && !m.disable_collide
                && matches!(
                    m.ttype,
                    ThingType::Actor | ThingType::Player | ThingType::Prop
                )
                && ray_body(&Body::of(m, m.pos), eye, u, length).is_some()
        })
    })
}

fn square_draw(
    material: &[u8],
    vertices: [render::world3d::particles::ParticleVertex; 4],
    arena: &mut FrameArena,
) -> GroupDraw {
    let mark = arena.mark();
    arena.push_polygon(vertices.iter().map(|v| WorldVertex {
        pos: f64v(v.pos),
        diffuse: v.colour,
        uv: [v.uv, [0.0, 0.0]],
    }));
    GroupDraw::new(
        Class::Particle,
        Some(super::reuse::mat_name(material)),
        arena.since(mark),
    )
}

/// The queued effects of a frame: `drawn` are the things drawn in this frame (world order, not attached
/// ones are filtered here), `flags` gives a thing's render-flag word, `attached` whether it is attached to another
/// thing; `right`/`up` are the camera axes, `eye` its position. The fans go into `arena`.
#[allow(clippy::too_many_arguments)]
pub fn frame(
    run: &mut Running,
    drawn: &[usize],
    flags: &dyn Fn(usize) -> i32,
    attached: &dyn Fn(usize) -> bool,
    eye: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    arena: &mut FrameArena,
    out: &mut Vec<GroupDraw>,
) {
    let real_s = f64::from(run.scene.real_step_ms) / 1000.0;
    let eye64 = f64v(eye);
    // §13.5 rev 9: the sight rays start in the sector that contains the camera (the walk's start sector, §5.1).
    let hint = run
        .world
        .party
        .first()
        .and_then(|&p| run.world.things[p].sector);
    // `world` §5.1 rev 14: the walk's start sector is the camera's kept sector.
    let start = run
        .camera
        .sector()
        .filter(|&s| s < run.world.sectors.len())
        .or_else(|| vtm_game::world::sectors::containing_sector(&run.world.sectors, eye, hint))
        .map(|s| s as u32);

    // Item 1: the walk-target marker, ageing by the real-time step; it ends after one second.
    let mut q = std::mem::take(&mut run.scene.queued);
    if let Some(m) = q.walk_marker.as_mut() {
        match walk_marker(m.point, m.normal, m.age_s) {
            Some(quad) => {
                let mark = arena.mark();
                arena.push_polygon(quad.iter().map(|v| WorldVertex {
                    pos: v.pos,
                    diffuse: v.diffuse,
                    uv: [v.uv, [0.0, 0.0]],
                }));
                out.push(GroupDraw::new(
                    Class::Particle,
                    Some(super::reuse::mat_name(WALK_MARKER_MATERIAL)),
                    arena.since(mark),
                ));
                m.age_s += real_s;
            }
            None => q.walk_marker = None,
        }
    }

    // Item 2: the twinkles of things with render flag 32, during a twinkle, at most 32.
    let now = run.scene.game_ms as i64;
    if let Some(w) = twinkle_weight(now, now - i64::from(run.scene.frame_ms)) {
        let (h, colour) = twinkle_look(w);
        let mut n = 0;
        for &ti in drawn {
            if n >= MAX_QUEUED {
                break;
            }
            if flags(ti) & RENDER_TWINKLE == 0 || attached(ti) {
                continue;
            }
            let pos = run.world.things[ti].position;
            if !sight(run, start, eye64, ti, 4.0) {
                continue;
            }
            out.push(square_draw(
                TWINKLE_MATERIAL,
                camera_square_corners(pos, h, colour, right, up),
                arena,
            ));
            n += 1;
        }
    }

    // Item 3: the halos of things with render flag 1 and a halo material: the fade follows the line of sight; at most
    // 32 are drawn.
    let mut n = 0;
    for &ti in drawn {
        if flags(ti) & RENDER_HALO == 0 {
            continue;
        }
        let t = &run.world.things[ti];
        let Some(material) = find(&t.modifiers, HALO_IMAGE_ID)
            .map(|m| m.name())
            .filter(|m| !m.is_empty())
        else {
            continue;
        };
        let size = find(&t.modifiers, HALO_HALF_SIDE_ID).map_or(32.0, |m| m.real());
        let rgba = find(&t.modifiers, HALO_COLOUR_ID).map_or([255.0, 255.0, 255.0, 0.0], |m| {
            let v = m.vec3();
            [
                v[0],
                v[1],
                v[2],
                f32::from_bits(u32::from_le_bytes([
                    m.payload[12],
                    m.payload[13],
                    m.payload[14],
                    m.payload[15],
                ])),
            ]
        });
        let pos = t.position;
        let clear = sight(run, start, eye64, ti, 0.0);
        let f = q.halos.entry(ti).or_insert(0.0);
        *f = halo_fade(*f, clear, real_s);
        if n < MAX_QUEUED {
            out.push(square_draw(
                material,
                camera_square_corners(pos, size, halo_colour(rgba, *f), right, up),
                arena,
            ));
            n += 1;
        }
    }
    run.scene.queued = q;
}
