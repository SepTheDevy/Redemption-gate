//! `loaded` record summaries of the world kinds `nil`, `nsd` and `ncp` (`loaded data` §5.2, with the
//! conventions of §4), computed from the file bytes by the parsers of this module.
//!
//! A file the game refuses (its format spec says so) has the summary `{"status": "rejected"}`. A file the
//! parser cannot read for any other reason has no summary ([`Error`] is returned).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use vtm_trace::dump::Loaded;
use vtm_trace::loaded::{LhField, LineHash, cp1252_to_string, fold_name, payload_hash, q};

use super::{Error, Kind, ncp, nil, nsd};
use crate::archive::ext;

/// A summary: field name to value.
pub type Summary = BTreeMap<String, Value>;

/// Type `name`: CP1252 text, case-folded, `\` to `/`.
pub fn name_text(b: &[u8]) -> String {
    fold_name(&cp1252_to_string(b))
}

/// Type `exact`: CP1252 text as written.
pub fn exact_text(b: &[u8]) -> String {
    cp1252_to_string(b)
}

fn real(v: f32) -> Value {
    serde_json::Number::from_f64(f64::from(v)).map_or(Value::Null, Value::Number)
}

fn reals(v: &[f32]) -> Value {
    Value::Array(v.iter().map(|&x| real(x)).collect())
}

fn name_or_null(b: &[u8]) -> Value {
    if b.is_empty() {
        Value::Null
    } else {
        Value::String(name_text(b))
    }
}

fn bbox_value(b: Option<[f32; 6]>) -> Value {
    b.map_or(Value::Null, |b| reals(&b))
}

fn qf(v: f32) -> LhField<'static> {
    LhField::Q(q(f64::from(v)))
}

fn int(v: impl Into<i64>) -> LhField<'static> {
    LhField::Int(v.into())
}

/// `lightmaps_sha256`: per lightmap in file order, width and height as `u16`
/// little-endian, then the decoded cells as `u16` little-endian.
pub fn lightmaps_sha256(lightmaps: &[nil::Lightmap]) -> String {
    let mut bytes = Vec::new();
    for l in lightmaps {
        bytes.extend_from_slice(&l.width.to_le_bytes());
        bytes.extend_from_slice(&l.height.to_le_bytes());
        for c in &l.cells {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    payload_hash(&bytes)
}

/// The `nil` summary of a parsed level.
pub fn nil_summary(lv: &nil::Level) -> Summary {
    let mut s = Summary::new();
    let mut put = |k: &str, v: Value| {
        s.insert(k.to_string(), v);
    };
    put("status", "ok".into());
    put("version", lv.version.into());
    put("materials", lv.materials.len().into());
    put(
        "material_names",
        Value::Array(
            lv.materials
                .iter()
                .map(|m| Value::String(name_text(m)))
                .collect(),
        ),
    );
    put("sectors", lv.sectors.len().into());
    put("vertices", lv.sum(|s| s.vertices.len()).into());
    put(
        "surface_vertices",
        lv.sum(|s| s.surface_vertices.len()).into(),
    );
    put("surfaces", lv.sum(|s| s.surfaces.len()).into());
    put("groups", lv.sum(|s| s.groups.len()).into());
    put("planes", lv.sum(|s| s.planes.len()).into());
    put("hull_planes", lv.sum(|s| s.hull_planes.len()).into());
    put("tree_nodes", lv.sum(|s| s.tree.len()).into());
    put("portals", lv.sum(|s| s.portals.len()).into());
    put("lights", lv.sum(|s| s.lights.len()).into());
    put("level_light", lv.has_level_light.into());
    put("path_nodes", lv.paths.nodes.len().into());
    put("path_links", lv.paths.links().into());
    put("path_planes", lv.paths.planes().into());
    put("lightmaps", lv.lightmaps.len().into());
    put(
        "lightmap_cells_nonzero",
        lv.lightmaps
            .iter()
            .map(|l| l.cells.iter().filter(|&&c| c != 0).count())
            .sum::<usize>()
            .into(),
    );
    put("ambient_floor", reals(&lv.ambient_floor));
    put("bbox", bbox_value(lv.vertex_bbox()));
    let mut lh = LineHash::new();
    for (si, sector) in lv.sectors.iter().enumerate() {
        for (vi, v) in sector.vertices.iter().enumerate() {
            lh.item(&[int(si as i64), int(vi as i64), qf(v[0]), qf(v[1]), qf(v[2])]);
        }
    }
    put("vertices_sha256", lh.finish().into());
    put("lightmaps_sha256", lightmaps_sha256(&lv.lightmaps).into());
    s
}

/// The `nsd` summary of a parsed scene.
pub fn nsd_summary(sc: &nsd::Scene) -> Summary {
    let mut s = Summary::new();
    let mut put = |k: &str, v: Value| {
        s.insert(k.to_string(), v);
    };
    put("status", "ok".into());
    put("version", sc.version.into());
    put("things", sc.things.len().into());
    put("template_files", sc.template_files.len().into());
    let templates: BTreeSet<String> = sc
        .things
        .iter()
        .filter_map(|t| t.base_template().map(name_text))
        .collect();
    put("templates_distinct", templates.len().into());
    let classes: BTreeSet<String> = sc
        .things
        .iter()
        .filter_map(|t| t.class().map(exact_text))
        .collect();
    put(
        "classes",
        Value::Array(classes.into_iter().map(Value::String).collect()),
    );
    let ids: BTreeSet<u32> = sc
        .things
        .iter()
        .flat_map(|t| t.modifiers.iter().map(|m| m.id))
        .collect();
    put(
        "modifier_ids",
        Value::Array(ids.into_iter().map(Value::from).collect()),
    );

    let mut things = LineHash::new();
    let mut params = LineHash::new();
    let mut textures = LineHash::new();
    for (ti, t) in sc.things.iter().enumerate() {
        let base = t.base_template().map(name_text);
        let class = t.class().map(exact_text);
        let mut f = vec![
            int(ti as i64),
            base.as_deref().map_or(LhField::Absent, LhField::Str),
            class.as_deref().map_or(LhField::Absent, LhField::Str),
        ];
        match t.position() {
            Some(p) => f.extend([qf(p[0]), qf(p[1]), qf(p[2])]),
            None => f.extend([LhField::Absent, LhField::Absent, LhField::Absent]),
        }
        f.push(t.sector().map_or(LhField::Absent, int));
        f.extend([
            int(t.modifiers.len() as i64),
            int(t.frames.len() as i64),
            int(t.params.len() as i64),
            LhField::Bool(t.mesh.is_some()),
            int(t.region_sectors.len() as i64),
            int(t.colours.len() as i64),
        ]);
        things.item(&f);
        for (pi, p) in t.params.iter().enumerate() {
            let text;
            let value = match &p.value {
                nsd::ParamValue::Word(w) => int(*w),
                nsd::ParamValue::Str(_) => {
                    text = exact_text(p.string().unwrap_or_default());
                    LhField::Str(&text)
                }
                nsd::ParamValue::None => LhField::Absent,
            };
            params.item(&[int(ti as i64), int(pi as i64), int(p.ty), value]);
        }
        if let Some(m) = &t.mesh {
            for tex in &m.textures {
                let n = name_text(tex);
                textures.item(&[int(ti as i64), LhField::Str(&n)]);
            }
        }
    }
    put("things_sha256", things.finish().into());
    put("params_sha256", params.finish().into());
    let meshes: Vec<&nsd::Mesh> = sc.things.iter().filter_map(|t| t.mesh.as_ref()).collect();
    put("meshes", meshes.len().into());
    put(
        "mesh_vertices",
        meshes
            .iter()
            .map(|m| m.vertices.len())
            .sum::<usize>()
            .into(),
    );
    put(
        "mesh_faces",
        meshes.iter().map(|m| m.faces.len()).sum::<usize>().into(),
    );
    put("mesh_textures_sha256", textures.finish().into());
    put("sector_sounds", sc.sounds.sector.len().into());
    put("point_sounds", sc.sounds.point.len().into());
    let mut sounds = LineHash::new();
    let lists = sc
        .sounds
        .sector
        .iter()
        .map(|x| ("sector", &x.name, &x.sectors))
        .chain(
            sc.sounds
                .point
                .iter()
                .map(|x| ("point", &x.name, &x.sectors)),
        );
    for (kind, name, sectors) in lists {
        let n = name_text(name);
        let mut f = vec![
            LhField::Str(kind),
            LhField::Str(&n),
            int(sectors.len() as i64),
        ];
        f.extend(sectors.iter().map(|&x| int(x)));
        sounds.item(&f);
    }
    put("sounds_sha256", sounds.finish().into());
    put("entrance_places", sc.entrance_places.len().into());
    put("interest_points", sc.interest_points.len().into());
    put("conversation_places", sc.conversation_places.len().into());
    let tr = &sc.trailer;
    put("music", name_or_null(&tr.music));
    put("ambient", name_or_null(&tr.ambient));
    put("music_volume", tr.music_volume.into());
    put("ambient_volume", tr.ambient_volume.into());
    put("room_type", tr.room_type.into());
    put("fog_mode", tr.fog_mode.into());
    put("fog_colour", reals(&tr.fog_colour));
    put("fog_near", real(tr.fog_near));
    put("fog_far", real(tr.fog_far));
    put("far_clip", real(tr.far_clip));
    let with_ext = |b: &[u8], x: &[u8]| {
        if b.is_empty() {
            Value::Null
        } else {
            Value::String(name_text(&ext::append(b, x)))
        }
    };
    put("sky_model", with_ext(&tr.sky_model, b"nod"));
    put("sky_anim", with_ext(&tr.sky_anim, b"nad"));
    s
}

/// The `ncp` summary of a parsed camera path.
pub fn ncp_summary(p: &ncp::Path) -> Summary {
    let mut s = Summary::new();
    s.insert("status".into(), "ok".into());
    s.insert("keys".into(), p.keys.len().into());
    s.insert("end_time".into(), real(p.end_time));
    s.insert("bbox".into(), bbox_value(p.position_bbox()));
    let mut lh = LineHash::new();
    for (i, k) in p.keys.iter().enumerate() {
        lh.item(&[
            int(i as i64),
            qf(k.time),
            qf(k.position[0]),
            qf(k.position[1]),
            qf(k.position[2]),
            qf(k.angles[0]),
            qf(k.angles[1]),
            qf(k.angles[2]),
        ]);
    }
    s.insert("keys_sha256".into(), lh.finish().into());
    s
}

/// The summary of a world file's bytes: `rejected` when the game refuses the file, an error when it cannot be read
/// otherwise.
pub fn summary(kind: Kind, data: &[u8]) -> Result<Summary, Error> {
    let r = match kind {
        Kind::Nil => nil::parse(data).map(|x| nil_summary(&x)),
        Kind::Nsd => nsd::parse(data).map(|x| nsd_summary(&x)),
        Kind::Ncp => ncp::parse(data).map(|x| ncp_summary(&x)),
    };
    match r {
        Err(e) if e.is_refused() => Ok(Summary::from([("status".to_string(), "rejected".into())])),
        r => r,
    }
}

/// The complete `loaded` record of a world file (`res` a locator of loaded data §3), reals rounded to 1/1000
/// and checked for completeness. `first_cp` is `None`.
pub fn loaded_record(res: &str, data: &[u8]) -> Result<Loaded, String> {
    let kind = Kind::of_name(res.as_bytes()).ok_or_else(|| format!("{res}: not a world file"))?;
    let sum = summary(kind, data).map_err(|e| format!("{res}: {e}"))?;
    let mut rec = Loaded::for_res(res, data.len() as u64, payload_hash(data), None, sum)
        .ok_or_else(|| format!("{res}: not a loaded kind"))?;
    rec.canonicalise();
    rec.check_complete()?;
    Ok(rec)
}
