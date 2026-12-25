//! Inspect the locations of the mortal Prague chapter without loading scripts or changing saves.
use std::path::Path;
use vtm_game::world::Install;

fn main() -> Result<(), String> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("Pass the local game archives directory")?;
    let verbose = std::env::args().any(|a| a == "--survey");
    let mut install = Install::open(Path::new(&dir))?;
    for (stem, scene) in [
        ("CNVT", "3_1"),
        ("CNVT", "3_3"),
        ("CTDY", "4_1"),
        ("OTDY", "4_1"),
        ("SMYD", "4_1"),
        ("IN4D", "4_1"),
        ("EGAT", "5_1"),
        ("UNIV", "4_1"),
        ("STHM", "4_1"),
        ("JUDBD", "4_1"),
        ("GOLDD", "4_1"),
        ("UNORD", "4_1"),
        ("HILLD", "4_1"),
        ("SIM1", "5_1"),
    ] {
        let map = format!("P1_{stem}.nil");
        let key = format!("{stem}_{scene}");
        let file = format!("{key}.nsd");
        let world = install
            .chronicle_location(map.as_bytes(), Some(file.as_bytes()), 0, b"christof")
            .map_err(|e| format!("{key}: {e}"))?;
        if world.scenes[1].is_none() || world.level.paths.nodes.is_empty() || world.party.is_empty()
        {
            return Err(format!("Missing scene, path or hero in {key}"));
        }
        println!(
            "Scene {key} · {} things · {} path nodes · party {:?}",
            world.things.len(),
            world.level.paths.nodes.len(),
            world.party
        );
        if !verbose {
            continue;
        }
        let txt = |x: &[u8]| String::from_utf8_lossy(x).to_string();
        for sc in world.scenes.iter().flatten() {
            println!(
                "SC {key} {} {}",
                txt(&sc.trailer.music),
                txt(&sc.trailer.ambient)
            );
        }
        for (prefix, points) in [
            ("DOOR", world.entrance_places()),
            ("TALK", world.conversation_places()),
        ] {
            for place in points.iter().filter(|p| p.order < 1 || prefix == "TALK") {
                println!(
                    "{prefix} {key} {} {} {:?} {}",
                    place.key, place.order, place.position, place.sector
                );
            }
        }
        for (i, t) in world.things.iter().enumerate() {
            let name = |v: &Option<Vec<u8>>| {
                String::from_utf8_lossy(v.as_deref().unwrap_or_default()).to_string()
            };
            let [x, y, z] = t.position;
            if t.tmpl.starts_with("szlachta") {
                let xp = vtm_game::rpg::combat::data::ActorCombatData::from_mods(&t.modifiers).xp;
                println!("XP {key} {i} {} {} {xp}", t.tmpl, t.max_health);
            }
            println!(
                "{key}|{i}|{}|{}|{x:.1},{y:.1},{z:.1}|{}|{}|{}|{:?}|{}|{}|{}|{:?}",
                t.tmpl,
                t.thing_type,
                name(&t.model),
                name(&t.class),
                t.count,
                t.region_sectors,
                name(&t.ai),
                t.flags,
                t.actor_flags,
                t.scene_key
            );
        }
    }
    Ok(())
}
