//! Real polygon and lens checks. Isolate geometric failures from gameplay
//! and scripted camera paths by sampling the same map the controller uses.
use super::{lighting, nav};
use vtm_game::camera::{
    Angles, Basis, Camera, NEAR,
    collision::{Space, Walls},
    pose::{add, length, scale, sub},
};
use vtm_game::sim::collide::query::{GeoLevel, Obstacles};
use vtm_game::world::Install;

#[test]
#[ignore = "Read campaign levels in VTM_DATA"]
fn installed_camera_clearance() {
    let data = std::env::var_os("VTM_DATA").unwrap();
    let mut install = Install::open(std::path::Path::new(&data)).unwrap();
    let files = install.res.list(&install.fs, b"Levels", b"nil");
    let mut checked = vec![];
    let mut vienna = 0;
    let (mut shots, mut old, mut errors, mut short, mut blocked, mut pans) = (0, 0, 0, 0, 0, 0);
    for file in files {
        let name = String::from_utf8_lossy(&file).to_ascii_lowercase();
        let tower = name.starts_with("v1_ste") || name.starts_with("v1_roof");
        if !name.starts_with("p1_") && !tower {
            continue;
        }
        let world = install.developer_start(&file, None, 0).unwrap();
        let place = lighting::Place::at(&world);
        if tower {
            vienna += 1;
        } else {
            if !lighting::STOPS.contains(&place) || checked.contains(&place) {
                continue;
            }
            checked.push(place);
        }
        let map = nav::Map::new(&world.level, 1, true);
        let geo = GeoLevel::new(&world.level);
        let mesh = Walls::new(&world.level);
        let space = Space {
            walls: &mesh,
            level: &geo,
            obstacles: &Obstacles::default(),
        };
        let mut controller = Camera::new();
        controller.frame_melee();
        let mut sites = 0;
        let mut fails = 0;
        let mut before = 0;
        let mut close = 0;
        for face in map
            .faces
            .iter()
            .filter(|f| !f.corners.is_empty())
            .step_by((map.faces.len() / 21).max(1))
            .take(20)
        {
            let centre = add(face.centre, [0., 0., 48.]);
            if geo.start_sector(None, centre.map(f64::from)).is_none() {
                continue;
            }
            sites += 1;
            for k in 0..12 {
                let yaw = 30. * k as f32;
                let horizontal = Basis::from_euler(Angles::new(0., 0., yaw));
                let pan = add(centre, scale(horizontal.forward, 900.));
                let end = space.slide(centre, pan, 19.);
                pans += 1;
                if geo.start_sector(None, end.map(f64::from)).is_none() {
                    panic!("Pan outside {name} from {centre:?} to {end:?}");
                }
                for (pitch, span, width, height, extra) in [
                    (280., 512., 1280, 720, 0.),
                    (303., 360., 2560, 1600, 0.12),
                    (340., 300., 2560, 1080, 0.22),
                    (
                        if place.prague_day() { 358. } else { 328. },
                        118.,
                        1024,
                        768,
                        0.,
                    ),
                ] {
                    controller.set_mines_viewport((width, height), extra);
                    let size = controller.lens_radius();
                    let basis = Basis::from_euler(Angles::new(pitch, 0., yaw));
                    let back = scale(basis.forward, -1.);
                    let (focus, eye) = space.frame(centre, None, back, span, size);
                    let length_after = length(sub(eye, focus));
                    shots += 1;
                    if length_after < 1. {
                        short += 1;
                        close += 1;
                    }
                    if length_after < span - 1. {
                        blocked += 1;
                    }
                    let legacy = geo
                        .follow_sweep_f32(None, centre, back, span, 10., space.obstacles)
                        .unwrap_or(span);
                    let old_eye = add(centre, scale(back, legacy));
                    let w = NEAR * (controller.fov() * 0.5).to_radians().tan();
                    let h = w * height as f32 / width as f32;
                    let clips = |p: [f32; 3], basis: Basis| {
                        if geo.start_sector(None, p.map(f64::from)).is_none() {
                            return true;
                        }
                        for (x, y) in [(-w, -h), (w, -h), (-w, h), (w, h)] {
                            let tip = add(
                                add(p, scale(basis.forward, NEAR)),
                                add(scale(basis.right, x), scale(basis.up, y)),
                            );
                            if length(sub(tip, space.limit(p, tip, 0.05))) > 0.06 {
                                return true;
                            }
                        }
                        false
                    };
                    if clips(old_eye, basis) {
                        old += 1;
                        before += 1;
                    }
                    let resolved = vtm_game::camera::collision::pitch(sub(eye, focus), pitch);
                    let adjusted = Basis::from_euler(Angles::new(resolved, 0., yaw));
                    let tilt = (extra * h / NEAR).atan().to_degrees().min(8.);
                    let tilted =
                        Basis::from_euler(Angles::new((resolved - tilt).max(272.), 0., yaw));
                    if clips(eye, adjusted) || clips(eye, tilted) || !mesh.clear(eye, size - 0.05) {
                        errors += 1;
                        fails += 1;
                        if fails < 3 {
                            println!(
                                "Clip {name} at {centre:?} eye {eye:?} yaw {yaw} pitch {pitch} radius {size}"
                            );
                        }
                    }
                }
            }
        }
        println!(
            "Check {name}: {sites} locations, {before} original clips, {fails} current clips, {close} short booms"
        );
        assert!(sites > 0);
    }
    println!(
        "Camera tested {shots} views, {pans} pans, {blocked} blocked, {short} short, {old} original clips, {errors} new clips, {} maps",
        checked.len() + vienna
    );
    assert_eq!(checked.len(), lighting::STOPS.len());
    assert!(vienna >= 4);
    assert!(shots > 5000 && blocked > 500 && blocked < shots);
    assert_eq!(errors, 0);
    assert_eq!(short, 0);
}

/// The doorways of a level in which a room is lost from sight while the camera glides through.
fn lost_in_doorways(install: &mut Install, file: &[u8]) -> (usize, Vec<String>) {
    use render::world3d::{
        projection::{CameraFrame, CameraRect, Lens},
        sectors::{WalkCamera, WalkPortal, sector_walk},
    };
    use vtm_game::world::sectors::{Link, containing_sector};
    let (mut doors, mut lost) = (0, vec![]);
    let Ok(world) = install.developer_start(file, None, 0) else {
        return (doors, lost);
    };
    let portal = |l: &Link| WalkPortal {
        target: l.target,
        corners: l.corners,
        normal: l.normal,
        enabled: true,
    };
    let portals: Vec<Vec<_>> = (world.sectors.iter())
        .map(|s| s.links.iter().map(portal).collect())
        .collect();
    let steps = [
        1.6, 0.4, 0.05, 0.012, 0.008, 0.001, 0., -0.001, -0.008, -0.05, -0.4, -1.6,
    ];
    for (s, sector) in world.sectors.iter().enumerate() {
        for l in &sector.links {
            let centre = scale(l.corners.into_iter().fold([0.; 3], add), 0.25);
            let across = sub(l.corners[1], l.corners[0]);
            // Two rooms can share a mere edge. Nobody looks through that.
            let tall = length(sub(l.corners[2], l.corners[1]));
            if length(across) < 40. || tall < 1. || l.normal[2].abs() > 0.1 || across[2].abs() > 1.
            {
                continue;
            }
            doors += 1;
            let along = scale(across, 1. / length(across));
            let level = [l.normal[0], l.normal[1], 0.];
            let back = scale(level, 1. / length(level));
            let mut kept = Some(s);
            for d in steps {
                let eye = add(centre, scale(l.normal, d));
                let held = containing_sector(&world.sectors, eye, kept);
                // Solid ground lies right behind a few openings. No camera gets there.
                if held.is_none() && d < -1. {
                    continue;
                }
                kept = held.or(kept);
                // A third room that reaches into the doorway is a matter of the level.
                let Some(from) = kept.filter(|k| [s, l.target].contains(k)) else {
                    continue;
                };
                // Ahead into the next room, back into the old one, and along the wall into both.
                for (way, whole) in [
                    (scale(back, -1.), Some(l.target)),
                    (back, Some(s)),
                    (along, None),
                    (scale(along, -1.), None),
                ] {
                    let forward = way.map(f64::from);
                    let cam = WalkCamera {
                        frame: CameraFrame {
                            pos: eye.map(f64::from),
                            right: [forward[1], -forward[0], 0.],
                            up: [0., 0., 1.],
                            forward,
                        },
                        view: CameraRect::from_size(0, 0, 100, 100),
                        lens: Lens {
                            fov_deg: 40.,
                            near: 1.,
                            far: 5000.,
                        },
                    };
                    let list = sector_walk(&portals, from, &cam);
                    let wide = |room| {
                        let seen = list.iter().find(|r| r.0 == room);
                        seen.map_or(0., |(_, r)| r.x1 - r.x0)
                    };
                    let (least, width) = match whole {
                        Some(room) => (95., wide(room)),
                        None => (36., wide(s).min(wide(l.target))),
                    };
                    if width < least {
                        let name = String::from_utf8_lossy(file);
                        let to = l.target;
                        lost.push(format!(
                            "{name} {s}>{to} {d} from {from}, {whole:?}: {width:.0} at {eye:.0?}"
                        ));
                    }
                }
            }
        }
    }
    (doors, lost)
}

/// A camera that glides through a doorway stands between two rooms for a picture or two. Both have to stay in sight.
#[test]
#[ignore = "Read campaign levels in VTM_DATA"]
fn a_doorway_never_hides_the_next_room() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let data = std::env::var_os("VTM_DATA").unwrap();
    let open = || Install::open(std::path::Path::new(&data)).unwrap();
    let install = open();
    let files = install.res.list(&install.fs, b"Levels", b"nil");
    let next = AtomicUsize::new(0);
    let read = || {
        let (mut install, mut doors, mut lost) = (open(), 0, vec![]);
        while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (n, rooms) = lost_in_doorways(&mut install, file);
            doors += n;
            lost.extend(rooms);
        }
        (doors, lost)
    };
    let (mut doors, mut lost) = (0, vec![]);
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..8).map(|_| scope.spawn(read)).collect();
        for part in parts {
            let (n, rooms) = part.join().unwrap();
            doors += n;
            lost.extend(rooms);
        }
    });
    lost.sort();
    assert!(doors > 20_000, "{doors}");
    assert!(
        lost.is_empty(),
        "{} looks through {doors} doorways\n{}",
        lost.len(),
        lost.join("\n")
    );
}
