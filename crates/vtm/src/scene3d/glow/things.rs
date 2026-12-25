//! The lamps, flames and signs that stand in a level as things: the glowing parts of their models, the halos painted
//! around small lamps, and the flames and arcs of their particle effects.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use render::world3d::particles::Definition;
use vtm_formats::nod::Nod;
use vtm_game::services::codex::thing_type::{CONTAINER, PROP};
use vtm_game::world::modifiers::{find, id};
use vtm_game::world::{Install, Thing, World};

use super::super::queued::{HALO_COLOUR_ID, HALO_HALF_SIDE_ID, HALO_IMAGE_ID, RENDER_HALO};
use super::super::{RENDER_DONTRENDER, mesh_model, object_of, template_render_flags};
use super::cluster::{Blob, Cells, Face, Point, nearest};
use super::effects::{self, ball};
use super::{
    Glowing, Light, METRE, PanelKind, Reader, dot, f64v, floors, foremost, len, sub, table,
};
use crate::game::{Assets, scene_record};

/// Lights of one kind and colour closer to each other than this are one light: the candles of a chandelier.
const TOGETHER: f64 = 1.1 * METRE;

/// The bright middle of a halo sprite as a share of its size.
const HALO_CORE: f64 = 0.25;

/// The light of one thing before its neighbours join it.
struct Found {
    thing: usize,
    light: Rc<Light>,
    blob: Blob,
}

/// The lights that stand in the level as things. Those that matter most come first.
pub(crate) fn things(install: &Install, assets: &mut Assets, world: &World) -> Vec<Glowing> {
    let mut reader = Reader::new(install);
    let mut models = HashMap::new();
    let mut effects = HashMap::new();
    let mut found = Vec::new();
    for (thing, t) in world.things.iter().enumerate() {
        let flags = template_render_flags(t);
        let (Some(sector), PROP | CONTAINER) = (t.sector, t.thing_type) else {
            continue;
        };
        if flags & RENDER_DONTRENDER != 0 {
            continue;
        }
        let at = object_of(t);
        let mut lights: Vec<(Rc<Light>, Blob)> = match &t.model {
            Some(name) => models
                .entry(name.to_ascii_lowercase())
                .or_insert_with(|| {
                    assets
                        .model(install, name)
                        .map_or_else(Vec::new, |m| parts(&m, &mut reader))
                })
                .clone(),
            None => scene_record(world, t)
                .and_then(|r| r.mesh.as_ref())
                .map_or_else(Vec::new, |m| parts(&mesh_model(m), &mut reader)),
        };
        if lights.is_empty() && flags & RENDER_HALO != 0 {
            lights.extend(halo(t));
        }
        if let Some(effect) = find(&t.modifiers, id::PARTICLES) {
            let name = String::from_utf8_lossy(effect.name()).to_ascii_lowercase();
            let light = effects
                .entry(name)
                .or_insert_with_key(|name| particles(install, name));
            lights.extend(light.clone());
        }
        found.extend(lights.into_iter().map(|(light, blob)| {
            let mut blob = blob.moved(&at);
            blob.sector = (blob.flow, sector);
            Found { thing, light, blob }
        }));
    }
    let floors = floors(&world.level);
    let mut out: Vec<Glowing> = join(found)
        .into_iter()
        .filter_map(|(first, count)| {
            let mut panel = first.blob.panel(&first.light)?;
            panel.floor = nearest(&floors, panel.centre);
            Some(Glowing {
                thing: first.thing,
                template: world.things[first.thing].tmpl.clone(),
                count,
                panel,
            })
        })
        .collect();
    out.sort_by(|a, b| foremost(&a.panel, &b.panel).then(a.thing.cmp(&b.thing)));
    out
}

/// The glowing parts of a model, in its own space and its pose of rest.
fn parts(model: &Nod, reader: &mut Reader) -> Vec<(Rc<Light>, Blob)> {
    let sources: Vec<_> = model
        .materials
        .iter()
        .map(|m| reader.source(m, false))
        .collect();
    if sources.iter().all(Option::is_none) {
        return Vec::new();
    }
    let mut cells = Cells::default();
    let (mut vertex, mut face) = (0, 0);
    for g in &model.groups {
        let vertices = model.vertices.get(vertex..vertex + usize::from(g.vertices));
        let faces = model.faces.get(face..face + usize::from(g.faces));
        vertex += usize::from(g.vertices);
        face += usize::from(g.faces);
        let material = usize::try_from(g.material).unwrap_or(usize::MAX);
        let (Some(vertices), Some(faces), Some(Some(source))) =
            (vertices, faces, sources.get(material))
        else {
            continue;
        };
        for f in faces {
            let [Some(a), Some(b), Some(c)] = f.map(|i| vertices.get(usize::from(i))) else {
                continue;
            };
            let corners = [a, b, c];
            let normal: Point =
                std::array::from_fn(|i| corners.iter().map(|v| f64::from(v.normal[i])).sum());
            let l = len(normal).max(f64::MIN_POSITIVE);
            cells.add(
                material,
                source,
                &Face {
                    points: &corners.map(|v| f64v(v.position)),
                    uv: &corners.map(|v| v.uv.map(f64::from)),
                    normal: normal.map(|c| c / l),
                    drawn: [f64::from(u8::from(source.own)); 3],
                    open: source.open,
                    sector: 0,
                },
            );
        }
    }
    cells.lights(&sources, &[])
}

/// The halo that the game paints around a thing: a small lamp that nothing else shows.
fn halo(t: &Thing) -> Option<(Rc<Light>, Blob)> {
    let image = find(&t.modifiers, HALO_IMAGE_ID)?.name();
    let size = find(&t.modifiers, HALO_HALF_SIDE_ID).map_or(32.0, |m| m.real());
    let colour = find(&t.modifiers, HALO_COLOUR_ID).map_or([255.0; 3], |m| m.vec3());
    let light = Light {
        kind: PanelKind::Lamp,
        style: None,
        material: String::from_utf8_lossy(image).to_ascii_lowercase(),
    };
    let half = HALO_CORE * f64::from(size);
    let colour = colour.map(|c| (f64::from(c) / 255.0).powi(2));
    Some((Rc::new(light), ball([0.0; 3], [half; 3], colour)))
}

/// The light of a particle effect, if it gives any.
fn particles(install: &Install, name: &str) -> Option<(Rc<Light>, Blob)> {
    let kind = table::emitter(name)?;
    let effect = install.tables.particles.get(name.as_bytes())?;
    let light = Light {
        kind,
        style: None,
        material: name.to_owned(),
    };
    Some((Rc::new(light), effects::light(&Definition::of(effect))))
}

/// Joins the lights that stand close together to the strongest of them, and counts the things they belong to.
fn join(mut found: Vec<Found>) -> Vec<(Found, usize)> {
    found.sort_by(|a, b| {
        b.blob
            .flow
            .total_cmp(&a.blob.flow)
            .then(a.thing.cmp(&b.thing))
    });
    let mut out: Vec<(Found, BTreeSet<usize>, Point)> = Vec::new();
    for f in found {
        let at = f.blob.middle();
        let near = out.iter_mut().find(|(first, _, middle)| {
            first.light.kind == f.light.kind
                && len(sub(at, *middle)) < TOGETHER
                && alike(first.blob.colour(), f.blob.colour())
        });
        match near {
            Some((first, things, _)) => {
                first.blob.add(&f.blob);
                things.insert(f.thing);
            }
            None => {
                let things = BTreeSet::from([f.thing]);
                out.push((f, things, at));
            }
        }
    }
    out.into_iter()
        .map(|(f, things, _)| (f, things.len()))
        .collect()
}

fn alike(a: Point, b: Point) -> bool {
    dot(a, b) > 0.95 * len(a) * len(b)
}

#[cfg(test)]
mod tests {
    use vtm_game::anim::pose::Affine;

    use super::*;

    fn flame(thing: usize, metres: f64, colour: [f64; 3]) -> Found {
        Found {
            thing,
            light: Rc::new(Light {
                kind: PanelKind::Flame,
                style: None,
                material: "candleflame".into(),
            }),
            blob: ball([metres * METRE, 0.0, 0.0], [2.0, 2.0, 4.0], colour),
        }
    }

    #[test]
    fn candles_close_together_are_one_light() {
        let (yellow, green) = ([1.0, 0.6, 0.1], [0.1, 1.0, 0.1]);
        let joined = join(vec![
            flame(0, 0.0, yellow),
            flame(1, 0.4, yellow),
            flame(2, 0.2, green),
            flame(3, 5.0, yellow),
        ]);
        let lights: Vec<_> = joined.iter().map(|(f, n)| (f.thing, *n)).collect();
        assert_eq!(lights, [(0, 2), (2, 1), (3, 1)]);
        assert!((joined[0].0.blob.middle()[0] - 0.2 * METRE).abs() < 1e-9);
    }

    #[test]
    fn two_glowing_parts_of_a_thing_count_once() {
        let lamp = [1.0, 0.6, 0.1];
        let joined = join(vec![
            flame(0, 0.0, lamp),
            flame(0, 0.3, lamp),
            flame(1, 0.6, lamp),
        ]);
        let lights: Vec<_> = joined.iter().map(|(f, n)| (f.thing, *n)).collect();
        assert_eq!(lights, [(0, 2)]);
    }

    #[test]
    fn a_thing_carries_its_light_with_it() {
        // A tube along x that hangs two units above the middle of its lamp.
        let tube = ball([0.0, 0.0, 2.0], [30.0, 1.0, 1.0], [1.0; 3]);
        // The lamp stands somewhere else and is turned by a quarter.
        let turned = tube.moved(&Affine {
            r: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            t: [100.0, 200.0, 300.0],
        });
        let light = flame(0, 0.0, [1.0; 3]).light;
        let panel = turned.panel(&light).unwrap();
        assert!(len(sub(panel.centre, [100.0, 200.0, 302.0])) < 1e-9);
        assert!(panel.axis[1].abs() > 0.999, "{panel:?}");
        assert!((panel.half[0] - 30.0).abs() < 1e-6, "{panel:?}");
        assert!(panel.round);
    }
}
