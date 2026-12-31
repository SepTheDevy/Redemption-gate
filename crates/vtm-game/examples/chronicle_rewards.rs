//! Read-only, one-pass XP inventory for the original single-player campaign.
//! See CHRONICLE-XP.md for the accounting assumptions and limitations.
use std::{collections::BTreeSet, path::Path};
use vtm_formats::{
    archive::{ResStream, Resource},
    chronicle::Chronicle,
    quest::QuestFile,
    text::read_lines_max,
};
use vtm_game::{
    rpg::combat::data::ActorCombatData,
    world::{Install, modifiers, thing::Key},
};
use vtm_platform::fs::{CMode, GameFs};

const CHAPTERS: [(&str, &str); 5] = [
    ("Prague", "p1_"),
    ("Vienna", "v1_"),
    ("Prague2", "p2_"),
    ("London", "l1_"),
    ("New_York", "n1_"),
];

#[derive(Default)]
struct Awards {
    n: usize,
    xp: u64,
}

impl Awards {
    fn record(&mut self, xp: u64) {
        self.n += 1;
        self.xp += xp;
    }
}

#[derive(Default)]
struct Budget {
    locations: usize,
    enemies: Awards,
    quests: Awards,
}

impl Budget {
    fn report(&self, label: &str) {
        let kills = self.enemies.xp;
        let quest = self.quests.xp;
        let total = kills + quest;
        let share = 100. * kills as f64 / total.max(1) as f64;
        println!(
            "{label:<15} {:>5} {:>8} {kills:>9} {:>7} {quest:>9} {total:>10} {share:>8.1}%",
            self.locations, self.enemies.n, self.quests.n
        );
    }
}

#[derive(Default)]
struct Survey {
    all: Budget,
    mines: Budget,
    seen: BTreeSet<(String, u32)>,
    bosses: BTreeSet<String>,
    duplicate: Awards,
    invulnerable: Awards,
    repeat_boss: Awards,
}

// A scene record may be loaded in several chapters, including in the level's
// own scene beneath a different location scene. Ignore runtime instance IDs.
impl Survey {
    fn accept(&mut self, key: &Key, xp: u64, invulnerable: bool, boss: Option<&str>) -> bool {
        let Key::Scene { stem, index, .. } = key else {
            return false;
        };
        if !self.seen.insert((stem.to_ascii_lowercase(), *index)) {
            self.duplicate.record(xp);
            return false;
        }
        if invulnerable {
            self.invulnerable.record(xp);
            return false;
        }
        if let Some(name) = boss
            && !self.bosses.insert(name.to_ascii_lowercase())
        {
            self.repeat_boss.record(xp);
            return false;
        }
        true
    }

    fn chapter(
        &mut self,
        install: &mut Install,
        route: Chronicle,
        prefix: &str,
    ) -> Result<Budget, String> {
        let actor = install
            .codex
            .type_value("ACTOR")
            .ok_or("Missing ACTOR type")?;
        let enemy = install
            .codex
            .team_value("ENEMY0")
            .ok_or("Missing ENEMY0 team")?;
        let invul = install.codex.actor_flag("INVUL");
        let dead = install.codex.actor_flag("DEAD");
        let mut chapter = Budget::default();
        for loc in route.locations {
            if loc.level.eq_ignore_ascii_case(b"dummy.nil") && loc.scene_name().is_none() {
                continue;
            }
            let world = install
                .chronicle_location(&loc.level, loc.scene_name(), 0, b"christof")
                .map_err(|e| e.to_string())?;
            if let Some(name) = loc.scene_name()
                && world.scenes[1].is_none()
            {
                // The engine also accepts locations without an optional overlay.
                eprintln!(
                    "{} has no readable location scene for {}. Counting only its level scene.",
                    world.level_stem,
                    String::from_utf8_lossy(name)
                );
            }
            let mine = prefix == "p1_"
                && matches!(world.level_stem.as_str(), "p1_sim1" | "p1_sim2" | "p1_sim3");
            chapter.locations += 1;
            self.all.locations += 1;
            self.mines.locations += usize::from(mine);
            for (i, t) in world.things.iter().enumerate() {
                if t.thing_type != actor
                    || t.team != enemy
                    || world.party.contains(&i)
                    || t.tmpl == "bat_flying"
                    || t.actor_flags & dead != 0
                    || t.health <= 0.
                {
                    continue;
                }
                // Refuse the generic 100 XP fallback for a missing id 53.
                if modifiers::find(&t.modifiers, 53).is_none() {
                    return Err(format!("Missing explicit reward on {}", t.tmpl));
                }
                let xp = ActorCombatData::from_mods(&t.modifiers).xp;
                if xp <= 0 {
                    continue;
                }
                let xp = xp as u64;
                let boss =
                    t.ai.as_deref()
                        .and_then(|ai| ai.get(..4))
                        .is_some_and(|s| s.eq_ignore_ascii_case(b"boss"));
                if !self.accept(
                    &t.key,
                    xp,
                    t.actor_flags & invul != 0,
                    boss.then_some(&t.tmpl),
                ) {
                    continue;
                }
                chapter.enemies.record(xp);
                self.all.enemies.record(xp);
                if mine {
                    self.mines.enemies.record(xp);
                }
            }
        }
        for name in install.res.list(&install.fs, b"quests", b"nqd") {
            let name = String::from_utf8_lossy(&name).to_ascii_lowercase();
            let Some(stem) = name.strip_suffix(".nqd").filter(|s| s.starts_with(prefix)) else {
                continue;
            };
            let mut file = install
                .res
                .open_resource(&install.fs, &Resource::Quest(stem.as_bytes()))
                .ok_or_else(|| format!("Missing {name}"))?;
            let q = QuestFile::parse(&read_lines_max(&mut file.stream, 510));
            let fields = q.quest.ok_or_else(|| format!("No QUEST in {name}"))?;
            let xp =
                u64::from(fields.value) + q.items.iter().map(|i| u64::from(i.value)).sum::<u64>();
            chapter.quests.record(xp);
            self.all.quests.record(xp);
            if stem == "p1_silvermines" {
                self.mines.quests.record(xp);
            }
        }
        if chapter.quests.n == 0 {
            return Err(format!("Missing quests for {prefix}"));
        }
        Ok(chapter)
    }
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let data = args
        .next()
        .ok_or("Usage: chronicle_rewards DATA [CHRONICLES_DIRECTORY]")?;
    let dir = args
        .next()
        .map_or_else(|| Path::new(&data).join("Chronicles"), Into::into);
    let routes =
        GameFs::new(&dir).map_err(|e| format!("Cannot read Chronicles directory ({e})"))?;
    let mut install = Install::open(Path::new(&data))?;
    let mut survey = Survey::default();
    println!("One pass through single-player reward tables, before script changes");
    println!("Chapter          Maps  Enemies   Kill XP  Quests  Quest XP      Total    Kill %");
    for (name, prefix) in CHAPTERS {
        let nsc = format!("{name}.nsc");
        let stream = routes
            .open_stream(
                nsc.as_bytes(),
                CMode {
                    write: false,
                    text: false,
                },
            )
            .map_err(|e| format!("{nsc}: {e}"))?;
        let lines = read_lines_max(&mut ResStream::Loose(stream), 510);
        let route = Chronicle::parse(&lines).map_err(|e| format!("{nsc}: {e:?}"))?;
        if route.flag_word() & 2 != 0 {
            return Err(format!("Unexpected multiplayer flag on {nsc}"));
        }
        survey.chapter(&mut install, route, prefix)?.report(name);
    }
    survey.all.report("Campaign");
    survey.mines.report("  Silver Mines");
    for (reason, count) in [
        ("Repeated scene records", survey.duplicate),
        ("Invulnerable at load", survey.invulnerable),
        ("Repeated boss templates", survey.repeat_boss),
    ] {
        println!("Excluded {} ({reason}), worth {} XP", count.n, count.xp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_instances_and_named_bosses_are_counted_once() {
        let mut s = Survey::default();
        let key = |index, instance| Key::Scene {
            stem: "test".into(),
            index,
            instance,
        };
        assert!(s.accept(&key(1, 1), 20, false, None));
        assert!(!s.accept(&key(1, 2), 20, false, None));
        assert!(s.accept(&key(2, 1), 20, false, None));
        assert!(!s.accept(&key(3, 1), 100, true, Some("boss")));
        assert!(s.accept(&key(4, 1), 100, false, Some("boss")));
        assert!(!s.accept(&key(5, 1), 100, false, Some("Boss")));
        assert!(!s.accept(&Key::Player("hero".into()), 100, false, None));
        assert_eq!(
            (s.duplicate.xp, s.invulnerable.xp, s.repeat_boss.xp),
            (20, 100, 100)
        );
    }
}
