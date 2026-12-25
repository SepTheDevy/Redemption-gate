//! Read-only inspection of all three Prague Silver Mines locations.
use std::path::Path;
use vtm_game::world::Install;

fn main() -> Result<(), String> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("Pass a directory with the original archives")?;
    let verbose = std::env::args().any(|a| a == "--survey");
    let rewards = std::env::args().any(|a| a == "--xp");
    let mut install = Install::open(Path::new(&dir))?;
    let actor = install
        .codex
        .type_value("ACTOR")
        .ok_or("Missing ACTOR type")?;
    for n in 1..=3 {
        let map = format!("P1_SIM{n}.nil");
        let scene = format!("SIM{n}_5_1.nsd");
        let world = install
            .chronicle_location(map.as_bytes(), Some(scene.as_bytes()), 0, b"christof")
            .map_err(|e| e.to_string())?;
        if world.scenes[1].is_none()
            || world.sectors.is_empty()
            || world.party.is_empty()
            || world.character.is_none()
        {
            return Err(format!("Missing map, scene or character in {map}"));
        }
        let mut roster = std::collections::BTreeMap::new();
        for (i, t) in world.things.iter().enumerate() {
            if t.thing_type == actor {
                *roster.entry(&t.tmpl).or_insert(0usize) += 1;
                if rewards {
                    let xp =
                        vtm_game::rpg::combat::data::ActorCombatData::from_mods(&t.modifiers).xp;
                    println!("XP|{n}|{i}|{}|{xp}", t.tmpl);
                }
            }
            if verbose {
                let name = |v: &Option<Vec<u8>>| {
                    String::from_utf8_lossy(v.as_deref().unwrap_or_default()).to_string()
                };
                let [x, y, z] = t.position;
                println!(
                    "T|{n}|{i}|{}|{}|{}|{x}|{y}|{z}|{}|{}|{}|{}|{:?}|{}|{:?}",
                    t.thing_type,
                    t.tmpl,
                    t.sector.unwrap_or(999),
                    name(&t.model),
                    name(&t.class),
                    t.count,
                    t.flags,
                    t.region_sectors,
                    name(&t.motion_set),
                    t.wielded
                );
            }
        }
        if roster.is_empty() {
            return Err(format!("No enemies in {map}"));
        }
        println!(
            "Silver Mines {n}: {} sectors, {} path nodes, party {:?}, {} actors {roster:?}",
            world.sectors.len(),
            world.level.paths.nodes.len(),
            world.party,
            roster.values().sum::<usize>()
        );
        if verbose {
            for (i, s) in world.level.sectors.iter().enumerate() {
                let mut vi = 0;
                for face in &s.surfaces {
                    let end = vi + face.vertex_count as usize;
                    if face.path_node >= 0 {
                        let pts: Vec<_> = s.surface_vertices[vi..end]
                            .iter()
                            .map(|v| s.vertices[v.vertex as usize])
                            .collect();
                        println!("F|{n}|{i}|{}|{pts:?}", face.path_node);
                    }
                    vi = end;
                }
            }
            for (i, node) in world.level.paths.nodes.iter().enumerate() {
                for link in &node.links {
                    println!(
                        "L|{n}|{i}|{}|{:?}|{:?}|{}|{}",
                        link.target, link.start, link.direction, link.length, link.flags
                    );
                }
            }
        }
    }
    Ok(())
}
