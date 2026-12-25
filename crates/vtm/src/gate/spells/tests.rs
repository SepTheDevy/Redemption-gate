use super::*;
use vtm_formats::archive::Resource;
#[test]
#[ignore = "Requires original Redemption archives in VTM_DATA"]
fn installed_discipline_library() {
    let path = std::env::var_os("VTM_DATA").unwrap();
    let db = vtm_game::world::Install::open(std::path::Path::new(&path)).unwrap();
    for &sign in Sign::ALL {
        let style = sign.style();
        let data = db
            .tables
            .disciplines
            .get(style.source)
            .unwrap_or_else(|| panic!("Missing cast {sign:?}"));
        let sound = data.sound.as_deref().expect("No cast sound");
        let name = sound.split(|&v| v == b'.').next().unwrap();
        assert!(
            db.res
                .open_resource(&db.fs, &Resource::Sound(name))
                .is_some(),
            "Missing voice {sign:?}: {}",
            String::from_utf8_lossy(sound)
        );
        let extra = (sign == Sign::Shadow).then_some(b"trail_shadow".as_slice());
        for name in [style.pad, style.cloud].into_iter().chain(extra) {
            let d = db
                .tables
                .particles
                .get(name)
                .unwrap_or_else(|| panic!("Missing emitter {sign:?}: {name:?}"));
            let e = render::world3d::particles::Definition::of(d);
            assert!(
                db.res
                    .open_resource(&db.fs, &Resource::Material(&e.material))
                    .is_some(),
                "Missing material {sign:?}: {}",
                String::from_utf8_lossy(&e.material)
            );
        }
    }
}

#[test]
#[ignore = "Decode power tray and status icons from the player's installation."]
fn installed_power_icons_are_drawable() {
    use crate::{data::GameData, present::UiImages};
    let root = std::env::var_os("VTM_DATA").unwrap();
    let mut images = UiImages::new(GameData::open(std::path::Path::new(&root), None));
    let mut icon = |name: &str| {
        let image = images
            .texture(format!("{name}.tga").as_bytes())
            .unwrap_or_else(|| panic!("Missing icon {name}"));
        let visible = (0..image.height as i32)
            .any(|y| (0..image.width as i32).any(|x| image.get(x, y).unwrap_or_default() != 0));
        assert!(visible, "Empty icon {name}");
    };
    use Gift::*;
    for g in [
        Read, Rigor, Call, Command, Fear, Awe, Gaze, Maw, Skin, Flame, Theft, Shape, Bone, Rage,
        Speed, Might, Endurance, Wisp, Cold, Shadow,
    ] {
        icon(g.icon());
        assert!(Sign::ALL.contains(&Sign::gift(g)));
    }
    for p in [
        Power::Mend,
        Power::Feed,
        Power::Strength,
        Power::Senses,
        Power::Feral,
        Power::Hordes,
        Power::Fortitude,
        Power::Potence,
        Power::Celerity,
        Power::Silence,
        Power::Unseen,
        Power::Soul,
    ]
    .into_iter()
    .chain(Art::ALL.iter().copied().map(Power::Art))
    {
        icon(p.icon());
        if p != Power::Feed {
            assert!(Sign::power(p).is_some_and(|s| Sign::ALL.contains(&s)));
        }
    }
}
