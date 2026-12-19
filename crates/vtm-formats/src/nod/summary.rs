//! The `nod` loaded-data summary.

use serde_json::Value;
use vtm_trace::loaded::{LhField, LineHash};

use super::{Nod, NodError, parse};
use crate::summary::{Summary, names, ok, qf, real, reals, rejected};

/// The summary of a `.nod` file.
pub fn summary(bytes: &[u8]) -> Summary {
    match parse(bytes) {
        Ok(p) => summary_of(&p.nod),
        Err(NodError::Version(_) | NodError::Truncated(_)) => rejected(),
    }
}

/// The summary of a parsed model.
pub fn summary_of(n: &Nod) -> Summary {
    let mut s = ok();
    let mut put = |k: &str, v: Value| {
        s.insert(k.into(), v);
    };
    put("version", n.version.into());
    put("materials", n.materials.len().into());
    put(
        "material_names",
        names(n.materials.iter().map(Vec::as_slice)),
    );
    put("bones", n.bones.len().into());
    put("meshes", n.mesh_names.len().into());
    put("mesh_names", names(n.mesh_names.iter().map(Vec::as_slice)));
    put("vertices", n.vertices.len().into());
    put("faces", n.faces.len().into());
    put("groups", n.groups.len().into());
    put("flags", n.flags.into());
    put("bounds", reals(&n.bounds));
    put("bbox", bbox(n));

    let hash = |f: &dyn Fn(&mut LineHash)| {
        let mut lh = LineHash::new();
        f(&mut lh);
        Value::from(lh.finish())
    };
    put(
        "positions_sha256",
        hash(&|lh| {
            for v in &n.vertices {
                lh.item(&v.position.map(qf));
            }
        }),
    );
    put(
        "normals_sha256",
        hash(&|lh| {
            for v in &n.vertices {
                lh.item(&v.normal.map(qf));
            }
        }),
    );
    put(
        "uvs_sha256",
        hash(&|lh| {
            for v in &n.vertices {
                lh.item(&v.uv.map(qf));
            }
        }),
    );
    put(
        "skin_sha256",
        hash(&|lh| {
            for v in &n.vertices {
                lh.item(&[LhField::Int(i64::from(v.bone)), qf(v.weight)]);
            }
        }),
    );
    put(
        "faces_sha256",
        hash(&|lh| {
            for f in &n.faces {
                lh.item(&f.map(|i| LhField::Int(i64::from(i))));
            }
        }),
    );
    let firsts = n.first_vertices();
    put(
        "groups_sha256",
        hash(&|lh| {
            for (g, first) in n.groups.iter().zip(&firsts) {
                let min = if n.lod.is_some() {
                    LhField::Int(i64::from(g.min_vertices))
                } else {
                    LhField::Absent
                };
                lh.item(&[
                    LhField::Int(i64::from(g.material)),
                    LhField::Int(i64::from(g.faces)),
                    LhField::Int(i64::from(g.vertices)),
                    LhField::Int(i64::from(*first)),
                    min,
                    LhField::Int(i64::from(g.mesh)),
                ]);
            }
        }),
    );
    put(
        "bones_sha256",
        hash(&|lh| {
            for b in &n.bones {
                let mut f = vec![
                    LhField::Int(i64::from(b.parent)),
                    LhField::Int(i64::from(b.first_child)),
                    LhField::Int(i64::from(b.next_sibling)),
                ];
                f.extend(b.rest_translation.map(qf));
                f.extend(b.inverse_rest.map(qf));
                lh.item(&f);
            }
        }),
    );
    put(
        "lod_sha256",
        match &n.lod {
            Some(lod) => hash(&|lh| {
                for &l in lod {
                    lh.item(&[LhField::Int(i64::from(l))]);
                }
            }),
            None => Value::Null,
        },
    );
    s
}

/// Minimum then maximum over the vertex positions; `null` without vertices.
fn bbox(n: &Nod) -> Value {
    let Some(first) = n.vertices.first() else {
        return Value::Null;
    };
    let mut lo = first.position;
    let mut hi = first.position;
    for v in &n.vertices {
        for k in 0..3 {
            lo[k] = lo[k].min(v.position[k]);
            hi[k] = hi[k].max(v.position[k]);
        }
    }
    Value::Array(lo.iter().chain(hi.iter()).map(|&x| real(x)).collect())
}
