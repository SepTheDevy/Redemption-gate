//! Pass plan of a single-texture world group with lightmap references.
//!
//! The plan covers the `script, no property` materials of `world_passes.tsv`. Other material classes are not
//! planned here.

/// One lightmap reference of a surface group: whether its light style is steady, and the style's current level v
/// (255 for a steady style).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightmapRef {
    pub steady: bool,
    pub level: u8,
}

/// A pass of the plan. `k` is the texture-factor grey of a `× K` pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// `rgb`: texture times diffuse, no lightmap.
    Rgb,
    /// `lightmappedwall`: the material times one full-level lightmap.
    LightmappedWall,
    /// `(lightmap-only)`: the first lightmap at full level.
    LightmapOnly,
    /// `lightmap` × K: the first lightmap at level k.
    Lightmap { k: u8 },
    /// `lightmapadd` × K: a further lightmap at level k, added.
    LightmapAdd { k: u8 },
    /// `fullmodulate`: the base texture multiplied in.
    FullModulate,
    /// `(vertex-colour-only)`: the vertex colour alone, for touched polygons without lightmaps.
    VertexColourOnly,
    /// The light splats of the polygon (class FAN), drawn between the lightmap passes and `fullmodulate`.
    Splats,
}

impl Pass {
    /// The name used in `world_passes.tsv`.
    pub fn name(self) -> &'static str {
        match self {
            Pass::Rgb => "rgb",
            Pass::LightmappedWall => "lightmappedwall",
            Pass::LightmapOnly => "(lightmap-only)",
            Pass::Lightmap { .. } => "lightmap",
            Pass::LightmapAdd { .. } => "lightmapadd",
            Pass::FullModulate => "fullmodulate",
            Pass::VertexColourOnly => "(vertex-colour-only)",
            Pass::Splats => "splats",
        }
    }
}

/// Plans the passes of a polygon of a single-texture group. `touched` is true for a polygon lit by a dynamic light in
/// the frame.
pub fn plan(refs: &[LightmapRef], touched: bool) -> Vec<Pass> {
    let active: Vec<LightmapRef> = refs.iter().copied().filter(|r| r.level > 0).collect();
    if touched {
        return plan_touched(refs, &active);
    }
    let r = refs.len();
    if r == 0 || active.is_empty() {
        return vec![Pass::Rgb];
    }
    if r == 1 && active[0].level == 255 {
        return vec![Pass::LightmappedWall];
    }
    let mut out = Vec::new();
    for (i, lm) in active.iter().enumerate() {
        out.push(match (i, lm.level) {
            (0, 255) => Pass::LightmapOnly,
            (0, k) => Pass::Lightmap { k },
            (_, k) => Pass::LightmapAdd { k },
        });
    }
    out.push(Pass::FullModulate);
    out
}

fn plan_touched(refs: &[LightmapRef], active: &[LightmapRef]) -> Vec<Pass> {
    let mut out = Vec::new();
    if refs.is_empty() {
        out.push(Pass::VertexColourOnly);
    } else {
        for (i, lm) in active.iter().enumerate() {
            out.push(if i == 0 {
                Pass::Lightmap { k: lm.level }
            } else {
                Pass::LightmapAdd { k: lm.level }
            });
        }
    }
    out.push(Pass::Splats);
    out.push(Pass::FullModulate);
    out
}

/// The pass a group's marks follow: the last pass of the group, i.e. the touched
/// list's last pass (`fullmodulate`) when a dynamic light touches the group, else the untouched list's last pass. The
/// marks are never drawn between two passes of the group or among its splats.
pub fn marks_follow(untouched: &[Pass], touched: &[Pass]) -> Option<Pass> {
    touched.last().or(untouched.last()).copied()
}

/// The non-splat passes of a plan, by name.
pub fn names(plan: &[Pass]) -> Vec<&'static str> {
    plan.iter()
        .filter(|p| **p != Pass::Splats)
        .map(|p| p.name())
        .collect()
}
