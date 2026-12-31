//! Things that stand in the way of the camera although nobody bumps into them.
use super::Running;
use vtm_game::camera::collision::Walls;
use vtm_game::sim::collide::{Body, box_of_model};
use vtm_game::sim::walk::stub::ShapeKind;
use vtm_game::world::{Install, Thing};

/// The box around the model of a thing.
fn hull(run: &Running, i: usize) -> Option<Body> {
    let m = &run.sim.things[i];
    let bounds = run.anims.get(i)?.as_ref()?.model.bounds;
    Some(Body {
        shape: ShapeKind::Box,
        bbox: box_of_model(None, Some(bounds)),
        ..Body::of(m, m.pos)
    })
}

/// Otto's van climbs and drives like a person, on a round foot as narrow as a table. It hides people like a wall, so
/// the camera gets the box of its model.
pub(super) fn van(run: &Running, i: usize) -> Option<Body> {
    let name = run.world.things[i].model.as_ref()?.to_ascii_lowercase();
    name.starts_with(b"ottovan").then(|| hull(run, i))?
}

/// A pane of glass that breaks later. It closes a window of the room, and behind it the lens would stand outside.
/// The level file holds its shape, not a model of its own.
pub(super) fn pane(run: &Running, i: usize) -> Option<Body> {
    let t = &run.world.things[i];
    if !t.tmpl.contains("glass") {
        return None;
    }
    let b = super::scene_record(&run.world, t)?.mesh.as_ref()?.bounds;
    let wide = (b[3] - b[0]).max(b[4] - b[1]);
    let m = &run.sim.things[i];
    (wide >= 130. && b[5] - b[2] >= 110.).then(|| Body {
        shape: ShapeKind::Box,
        bbox: box_of_model(Some(b), None),
        ..Body::of(m, m.pos)
    })
}

/// Candles, jugs and other small things that nobody bumps into. Close to the lens each of them hides a face.
pub(super) fn clutter(run: &Running, i: usize) -> Option<Body> {
    const AIR: [&[u8]; 8] = [
        b"flame", b"glow", b"light", b"smoke", b"fog", b"mist", b"web", b"spark",
    ];
    let t = &run.world.things[i];
    let name = t.model.as_ref()?.to_ascii_lowercase();
    let airy = AIR.iter().any(|a| name.windows(a.len()).any(|w| w == *a));
    if airy || matches!(t.thing_type, 0 | 7) {
        return None;
    }
    let b = run.anims.get(i)?.as_ref()?.model.bounds;
    let [x, y, z] = [b[3] - b[0], b[4] - b[1], b[5] - b[2]];
    let small = z >= 12. && x.min(y) >= 6. && x.max(y).max(z) <= 130.;
    small.then(|| hull(run, i))?
}

/// Furniture that stands around somebody, such as the wall of monitors Dev/Null sits in.
pub(super) struct Shelves {
    pub things: Vec<usize>,
    pub faces: Walls,
}

/// One box around the whole of it would hide whoever sits there from every side alike. The films get its faces
/// instead, and find the gaps and the open side.
fn shelves(run: &mut Running, install: &Install) -> Option<Shelves> {
    let prop = install.codex.type_value("PROP")?;
    let (mut things, mut faces) = (Vec::new(), Vec::new());
    for (i, t) in run.world.things.iter().enumerate() {
        // The camera knows what is made to stop it, and trees fade by themselves.
        if t.thing_type != prop || run.sim.things[i].camera_block {
            continue;
        }
        let name = t.model.as_ref().map(|name| name.to_ascii_lowercase());
        let Some(name) = name.filter(|name| !name.windows(4).any(|w| w == b"tree")) else {
            continue;
        };
        let Some(model) = run.assets.model(install, &name) else {
            continue;
        };
        let b = model.bounds;
        if (b[3] - b[0]).min(b[4] - b[1]) < 130. || b[5] - b[2] < 110. {
            continue;
        }
        let inside = |p: &Thing| {
            let way: [f32; 3] = std::array::from_fn(|k| p.position[k] - t.position[k]);
            let at = t
                .rotation
                .map(|row| (0..3).map(|k| row[k] * way[k]).sum::<f32>());
            matches!(p.thing_type, 0 | 7)
                && (0..3).all(|k| at[k] > b[k] - 1. && at[k] < b[k + 3] + 1.)
        };
        if !run.world.things.iter().any(inside) {
            continue;
        }
        things.push(i);
        let place = |v: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|k| {
                t.position[k] + (0..3).map(|j| v[j] * t.rotation[j][k]).sum::<f32>()
            })
        };
        let firsts = model.first_vertices().into_iter().zip(model.first_faces());
        for (group, (vertex, face)) in model.groups.iter().zip(firsts) {
            let own = &model.faces[face as usize..][..usize::from(group.faces)];
            let corner = |n: u16| place(model.vertices[vertex as usize + usize::from(n)].position);
            faces.extend(own.iter().map(|f| f.map(corner)));
        }
    }
    (!things.is_empty()).then(|| Shelves {
        things,
        faces: Walls::of(faces),
    })
}

impl Running {
    /// Looks for the furniture that stands around people. Where it stands is settled when a room is loaded.
    pub(crate) fn find_shelves(&mut self, install: &Install) {
        self.camera_shelves = shelves(self, install);
    }
}
