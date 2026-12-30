//! The regions that stop the follow camera: a region thing
//! listed for a sector whose region flags have `REGION_CAMERACLIP` (Codex value 2; the region flags of
//! template modifier 91, `load` §4.3, or `CodexRegion.SetRegionFlags`, `natives seq` §11) and that has an
//! inline mesh with hull planes. O (rev 9): `m4/cam_mouselook` s 23 … 25 stop at the region `scene:p1_cnvt#0`
//! (`mouselook_region.tsv`, V27).

use vtm_game::sim::collide::query::Region;
use vtm_game::sim::path::level::Plane;

use crate::game::{Running, scene_record};

/// `Codex.REGION_CAMERACLIP`.
pub const REGION_CAMERACLIP: i32 = 2;

/// The camera's region volumes of the running location, in the order of the things: per region its position, its
/// own axes (the rows of its rotation), its hull planes and the sectors that list it.
pub fn camera_clip_regions(run: &Running) -> Vec<Region> {
    let mut out = Vec::new();
    for (r, t) in run.world.things.iter().enumerate() {
        // Most things cannot clip a camera. Avoid searching every sector for them.
        if run.gone.get(r).copied().unwrap_or(true) || run.region_flags(r) & REGION_CAMERACLIP == 0
        {
            continue;
        }
        let sectors: Vec<u32> = run
            .world
            .sectors
            .iter()
            .enumerate()
            .filter(|(_, s)| s.regions.contains(&r))
            .map(|(i, _)| i as u32)
            .collect();
        if sectors.is_empty() {
            continue;
        }
        let Some(mesh) = scene_record(&run.world, t).and_then(|rec| rec.mesh.as_ref()) else {
            continue;
        };
        if mesh.hull_planes.is_empty() {
            continue;
        }
        let v = |a: [f32; 3]| a.map(f64::from);
        out.push(Region {
            sectors,
            pos: v(t.position),
            axes: t.rotation.map(v),
            hull: mesh
                .hull_planes
                .iter()
                .map(|p| Plane {
                    normal: v(p.normal),
                    d: f64::from(p.d),
                })
                .collect(),
        });
    }
    out
}
