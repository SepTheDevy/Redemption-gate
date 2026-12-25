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
