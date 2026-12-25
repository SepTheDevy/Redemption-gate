//! Hands the walls of a level to the thread that works out what light they throw on.
use super::{Interior, Painted, Place, Point};
use render::air::Confines;
use render::bounce::{Face, Probes, bake};
use render::lights::{Light, Table};
use render::sight::Sights;
use render::style::{Style, manner::Plain};
use render::weather::Roofs;
use std::sync::Arc;

/// Works out beside the running game what every wall throws on and leaves it in the room.
/// `paint` has the mean colour of every material. Pictures taken for a comparison wait for it.
pub(crate) fn throw_light(
    room: &Interior,
    painted: Painted,
    paint: &[Option<Point>],
    place: Place,
) {
    let sky = if place.outdoor() {
        open_sky(room)
    } else {
        [[0.; 3]; 2]
    };
    let job = Job::new(painted, room, paint, sky);
    let (sights, bounce) = (room.sights.clone(), room.bounce.clone());
    let (air, plumes) = (room.air.clone(), room.plumes.clone());
    let (roofs, bounds, open) = (room.roofs.clone(), room.bounds, place.outdoor());
    let work = move || {
        let _ = air.set(Confines::new(&job.style, &plumes, &job.painted.walls));
        let _ = roofs.set(Roofs::new(&job.style, &job.painted.walls, bounds, open));
        let _ = sights.set(job.sights());
        let _ = bounce.set(job.run());
    };
    match std::thread::Builder::new()
        .name("bounce".into())
        .spawn(work)
    {
        Ok(thread) if std::env::args().any(|a| a == "--verify") => {
            let _ = thread.join();
        }
        Ok(_) => {}
        Err(e) => log::warn!("No bounced light: {e}"),
    }
}

/// The lighting panel can make lamps reach further than they came.
const FURTHER: f32 = 1.3;

/// What the walls of a level throw back on the whole.
const PLASTER: f32 = 0.3;
/// No wall throws back more, not even snow.
const SNOW: f32 = 0.75;
/// Light from a red carpet looks redder on the wall than the carpet itself.
const RICHER: f32 = 1.3;

pub(super) fn luma(c: Point) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

/// What every group of faces throws back. The pictures of the game are as dark as coal, so they are
/// raised together until the level is as bright as plaster. Some still stay darker than others.
///
/// `faces` has the corners and the group of each face and `groups` the material of each group.
fn thrown_back<'a>(
    faces: impl Iterator<Item = (&'a [Point; 3], u32)>,
    groups: impl Iterator<Item = u32>,
    paint: &[Option<Point>],
) -> Vec<Point> {
    let own: Vec<_> = groups
        .map(|material| {
            let c = paint.get(material as usize).copied().flatten()?;
            // The same lift the light pass gives to dark pictures.
            let lift = luma(c).max(0.004).powf(-0.3);
            Some(c.map(|c| c * lift))
        })
        .collect();
    let (mut sum, mut all) = (0., 0.);
    for ([a, b, c], group) in faces {
        if let Some(own) = own[group as usize] {
            let area = triangle(*a, *b, *c);
            sum += area * luma(own);
            all += area;
        }
    }
    let raise = if sum > 0. { PLASTER * all / sum } else { 1. };
    let back = |c: Point| {
        let grey = luma(c);
        c.map(|c| ((grey + (c - grey) * RICHER) * raise).clamp(0.02, SNOW))
    };
    own.into_iter()
        .map(|c| c.map_or([PLASTER; 3], back))
        .collect()
}

fn triangle(a: Point, b: Point, c: Point) -> f32 {
    let [u, v] = [b, c].map(|p| -> Point { std::array::from_fn(|k| p[k] - a[k]) });
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    cross.iter().map(|c| c * c).sum::<f32>().sqrt() * 0.5
}

/// Light from straight above and from the horizon. Level ground under it gets the fill of the
/// place.
fn open_sky(room: &Interior) -> [Point; 2] {
    let plain = Plain {
        haze: room.palette.haze,
        density: 0.,
        fill: room.fill,
    };
    let [_, _, _, [r, g, b, _], ..] = room.style.manner(&plain);
    [[r, g, b].map(|c| c * 1.15), [r, g, b].map(|c| c * 0.85)]
}

/// Everything the thread needs of a level, so that the level itself stays with the game.
struct Job {
    painted: Painted,
    faces: Vec<Face>,
    lamps: Table,
    style: Arc<Style>,
    sky: [Point; 2],
}

impl Job {
    /// `sky` is the light from straight above and from the horizon, black for a place under a roof.
    fn new(painted: Painted, room: &Interior, paint: &[Option<Point>], sky: [Point; 2]) -> Self {
        let faces = painted.corners.as_chunks().0.iter();
        let groups = thrown_back(
            faces.zip(painted.faces.iter().map(|f| f.group)),
            painted.groups.iter().map(|g| g.material),
            paint,
        );
        Self {
            // What shines has a lamp of its own and must not light the room twice.
            faces: painted
                .faces
                .iter()
                .map(|f| Face {
                    colour: groups[f.group as usize],
                    glow: [0.; 3],
                })
                .collect(),
            painted,
            lamps: Table::new(room.bounds, room.lights.clone()),
            style: room.style.clone(),
            sky,
        }
    }

    /// Numbered like the lamps on the graphics card.
    fn sights(&self) -> Sights {
        let lamps: Vec<_> = self
            .lamps
            .lights
            .iter()
            .map(|l| Light {
                reach: l.reach * FURTHER,
                ..*l
            })
            .collect();
        Sights::new(&lamps, &self.painted.corners, &self.painted.walls)
    }

    fn run(&self) -> Probes {
        let mut probes = bake(&render::bounce::Place {
            corners: &self.painted.corners,
            faces: &self.faces,
            walls: &self.painted.walls,
            lamps: &self.lamps,
            painted: &|hit, at| self.style.painted.shown(self.painted.light(hit, at)),
            sky: self.sky,
        });
        // The first row says where the probe hangs.
        for light in probes.list.iter_mut().flat_map(|p| &mut p[1..]).flatten() {
            *light *= self.style.bounce;
        }
        probes
    }
}

#[cfg(test)]
mod tests {
    use super::super::geometry;
    use super::*;
    use vtm_game::world::Install;

    #[test]
    fn walls_throw_back_their_own_colour() {
        let floor = |z: f32| [[0., 0., z], [100., 0., z], [0., 100., z]];
        let faces = [(floor(0.), 0), (floor(1.), 1), (floor(2.), 2)];
        let paint = [Some([0.08, 0.01, 0.01]), Some([0.02; 3]), None];
        let back = thrown_back(
            faces.iter().map(|(f, g)| (f, *g)),
            [0, 1, 2].into_iter(),
            &paint,
        );
        let [red, grey, bare] = back[..] else {
            panic!("three groups");
        };
        // The dark level throws back as much as one of plaster, and the red floor stays red.
        let whole = (luma(red) + luma(grey)) / 2.;
        assert!((whole - PLASTER).abs() < 0.08, "{whole}");
        assert!(red[0] > 5. * red[1] && red[0] <= SNOW);
        assert!((grey[0] - grey[2]).abs() < 1e-6);
        assert_eq!(bare, [PLASTER; 3]);
        // A level without a single picture is all plaster.
        let none = thrown_back(faces.iter().map(|(f, g)| (f, *g)), 0..3, &[]);
        assert_eq!(none, [[PLASTER; 3]; 3]);
    }

    /// Holds the kept walls of the lamps in one level against rays through the level itself:
    /// VTM_DATA=<Data>, and VTM_LEVEL for another than the Orsi mansion.
    #[test]
    #[ignore = "needs an installed game"]
    fn kept_walls_of_a_level_agree_with_rays() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let level = std::env::var("VTM_LEVEL").unwrap_or("v1_orsi".into());
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let w = install.developer_start(level.as_bytes(), None, 0).unwrap();
        let (room, _) = geometry(&w, Place::at(&w), &[], &[]);
        let job = Job::new(Painted::new(&w), &room, &[], [[0.; 3]; 2]);
        let sights = job.sights();
        let faces = job.painted.corners.as_chunks::<3>().0;
        // Open and hidden places, and how many of each the kept walls get wrong.
        let mut seen = [[0; 2]; 2];
        for i in 0..200_000_usize {
            let share = |k: f64| ((i + 1) as f64 * k).fract() as f32;
            let [a, b, c] = faces[i * 7919 % faces.len()];
            let (s, t) = (share(0.754_877_67), share(0.569_840_3));
            let (s, t) = if s + t > 1. { (1. - s, 1. - t) } else { (s, t) };
            let [u, v]: [Point; 2] = [b, c].map(|p| std::array::from_fn(|k| p[k] - a[k]));
            let front = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let long = front.iter().map(|c| c * c).sum::<f32>().sqrt();
            if long < 1. {
                continue;
            }
            let p: Point =
                std::array::from_fn(|k| a[k] + s * u[k] + t * v[k] + front[k] * 20. / long);
            for lamp in job.lamps.around(p) {
                let light = &job.lamps.lights[lamp];
                let d = (0..3).map(|k| (light.at[k] - p[k]).powi(2)).sum::<f32>();
                if !light.shadow || !(1e4..light.reach * light.reach).contains(&d) {
                    continue;
                }
                // Near an edge a single ray tells nothing, so all around the lamp must agree.
                let open = (0..6).filter(|k| {
                    let mut from = light.at;
                    from[k % 3] += if *k > 2 { 15. } else { -15. };
                    job.painted.walls.open(p, from)
                });
                let open = match open.count() {
                    6 => 0,
                    0 => 1,
                    _ => continue,
                };
                let hidden = sights.hides(lamp, light.at, p);
                seen[open][usize::from(hidden != (open == 1))] += 1;
            }
        }
        println!("{level}, [right, wrong] in the open and in the shadow: {seen:?}");
        let wrong = seen.map(|[right, wrong]| f64::from(wrong) / f64::from(right + wrong));
        assert!(
            seen[0][0] > 10_000 && wrong[0] < 0.02 && wrong[1] < 0.05,
            "{wrong:?}"
        );
    }

    /// Prints how many probes every installed level gets and how long they take:
    /// VTM_DATA=<Data>.
    #[test]
    #[ignore = "needs an installed game"]
    fn bounce_of_every_level() {
        let data = std::env::var_os("VTM_DATA").unwrap();
        let mut install = Install::open(std::path::Path::new(&data)).unwrap();
        let mut slowest = (0., String::new());
        for level in &install.res.list(&install.fs, b"Levels", b"nil") {
            let name = String::from_utf8_lossy(level).to_ascii_lowercase();
            let Ok(w) = install.developer_start(level, None, 0) else {
                continue;
            };
            let place = Place::at(&w);
            let (room, _) = geometry(&w, place, &[], &[]);
            let start = std::time::Instant::now();
            let sky = if place.outdoor() {
                open_sky(&room)
            } else {
                [[0.; 3]; 2]
            };
            let paint = crate::scene3d::glow::paint(&install, &w);
            let read = start.elapsed().as_secs_f64() * 1000.;
            let job = Job::new(Painted::new(&w), &room, &paint, sky);
            let ready = start.elapsed().as_secs_f64() * 1000.;
            let probes = job.run();
            let took = start.elapsed().as_secs_f64() * 1000.;
            let mean: f32 =
                probes.list.iter().map(|p| p[2][3]).sum::<f32>() / probes.list.len().max(1) as f32;
            println!(
                "{name} probes {} of {} every {:.1} m from {} triangles {read:.0} + {:.0} + {:.0} ms \
                 mean {mean:.3}",
                probes.list.len(),
                probes.index.len(),
                probes.cell / 55.,
                job.faces.len(),
                ready - read,
                took - ready,
            );
            assert!(
                probes
                    .list
                    .iter()
                    .flatten()
                    .flatten()
                    .all(|v| v.is_finite())
            );
            if took > slowest.0 {
                slowest = (took, name);
            }
        }
        println!("Slowest {slowest:?}");
    }
}
