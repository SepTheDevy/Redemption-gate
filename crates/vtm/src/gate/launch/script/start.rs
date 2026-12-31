//! Builds the campaign a script begins with. It never touches a real save.
use super::super::*;
use super::parse::{Command, Start};
use std::path::Path;

/// Everything the load loop needs to begin again.
pub(super) struct First {
    pub campaign: Campaign,
    pub resume: Option<resume::Quick>,
    pub title: bool,
    pub seed: u64,
    pub open: Option<Panel>,
}
/// The wishes written so far. Later lines replace earlier ones.
pub(super) struct Setup {
    pub start: Start,
    pub company: Vec<Person>,
    pub seed: u64,
    pub xp: u32,
    pub new_screen: bool,
    pub settings: Option<String>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            start: Start::Mine,
            company: vec![],
            seed: 1234,
            xp: 0,
            new_screen: false,
            settings: None,
        }
    }
}
impl Setup {
    pub fn take(&mut self, c: &Command) {
        match c {
            Command::Start(s) => self.start = s.clone(),
            Command::Company(p) => self.company.clone_from(p),
            Command::Seed(n) => self.seed = *n,
            Command::Learned(n) => self.xp = *n,
            Command::NewScreen => self.new_screen = true,
            Command::Settings(from) => self.settings = Some(from.clone()),
            _ => {}
        }
    }
    pub fn first(&self, saves: Option<&Path>) -> Result<First, String> {
        if let Some(from) = &self.settings {
            wishes(Path::new(from), saves)?;
        }
        let mut resume = None;
        let fresh = || Campaign::default().with_finds(self.seed);
        let mut campaign = match &self.start {
            Start::Chapter(n) => chapter(*n)?.with_finds(self.seed),
            Start::Before(cue) => turns::before(*cue)
                .ok_or_else(|| format!("{cue:?} does not begin by itself in a chapter"))?
                .with_finds(self.seed),
            Start::Prague(room, later) => prague(room, *later)?.with_finds(self.seed),
            Start::Save(file) => {
                let (c, quick) = copied(Path::new(file), saves)?;
                resume = quick;
                c
            }
            _ => fresh(),
        };
        for &p in &self.company {
            if resume.is_some() {
                return Err("a save in the middle of a turn keeps its own company".into());
            }
            join(&mut campaign, p)?;
        }
        // Foes of the second mine, a state that can be saved.
        for key in 0..256 {
            let paid = training::enemy_xp(2, key) > 0;
            let more = campaign.available_xp() < self.xp;
            let beaten = &mut campaign.floors[1].defeated;
            if paid && more && !beaten.contains(&key) {
                beaten.push(key);
            }
        }
        // For more, foes that stand nowhere, so that nobody is missing on the
        // way. Such a game cannot be saved.
        for id in 50_000..60_000 {
            if campaign.available_xp() >= self.xp {
                break;
            }
            campaign.journey.night.defeated.push(id);
        }
        Ok(First {
            campaign,
            resume,
            title: self.start == Start::Title,
            seed: self.seed,
            open: match self.start {
                Start::Training => Some(Panel::Training),
                Start::Camp => Some(Panel::Camp),
                _ => None,
            },
        })
    }
}
fn vampire() -> vitae::Vitae {
    let mut v = vitae::Vitae::christof(true);
    v.instructed = true;
    v
}
fn playable(n: u8) -> bool {
    // The three barricaded streets have scenery but no playable return
    // chapter. Home's validation correctly rejects a save inside them.
    !matches!(n, 67..=69) && !crate::gate::chronicle::location(n).1.is_empty()
}
/// Use an actual stage of the campaign, so the first autosave can be resumed.
fn chapter(n: u8) -> Result<Campaign, String> {
    if !playable(n) {
        let all: Vec<_> = (0..=u8::MAX)
            .filter(|&i| playable(i))
            .map(|i| i.to_string())
            .collect();
        return Err(format!("there is no chapter {n}, only {}", all.join(" ")));
    }
    turns::chapter(n).ok_or_else(|| format!("no valid starting route for chapter {n}"))
}
/// The first act has names in place of chapter numbers.
fn prague(name: &str, later: bool) -> Result<Campaign, String> {
    use prague::Room::*;
    let rooms = [
        Night, Patrol, NightGate, Assault, LastWalk, Refuge, Recovery, Convent, OldTown, EastGate,
        Smithy, Inn, University, Thomas, Bridge, Lane, Shop, Hill, Mines,
    ];
    let room = rooms
        .into_iter()
        .find(|r| format!("{r:?}").eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("there is no {name} in Prague, only {rooms:?}"))?;
    let mut c = Campaign::default().opening();
    c.level_mut().defeated.extend([62, 63]);
    if room == Night {
        return Ok(Campaign::default().opening());
    }
    c = c.daylight(true);
    if later {
        c.floors[2].defeated.push(43);
        c.journey.reported = true;
    }
    if matches!(room, Refuge) {
        c.journey.vitae = Some(vitae::Vitae::christof(true));
    }
    Ok(c.enter(room, 0))
}
/// Reads the player's file once and leaves a copy in the private profile.
fn copied(file: &Path, saves: Option<&Path>) -> Result<(Campaign, Option<resume::Quick>), String> {
    let bad = |e: &dyn std::fmt::Display| format!("cannot use the save {}. {e}", file.display());
    let dir = saves.ok_or("no private profile")?;
    let bytes = std::fs::read(file).map_err(|e| bad(&e))?;
    let copy = dir.join("ui-script-save.json");
    std::fs::write(&copy, bytes).map_err(|e| bad(&e))?;
    resume::read_slot(&copy).map_err(|e| bad(&e))
}
/// The player's settings and keys, as copies in the private profile.
fn wishes(from: &Path, saves: Option<&Path>) -> Result<(), String> {
    let dir = saves.ok_or("no private profile")?;
    let mut found = false;
    for name in ["interface.json", "controls.json"] {
        let file = from.join(name);
        if file.is_file() {
            std::fs::copy(&file, dir.join(name))
                .map_err(|e| format!("cannot copy {}. {e}", file.display()))?;
            found = true;
        }
    }
    if found {
        Ok(())
    } else {
        Err(format!("no settings in {}", from.display()))
    }
}
/// Lets somebody join by the story's own door, with the flags it asks for.
pub(super) fn join(c: &mut Campaign, p: Person) -> Result<(), String> {
    if c.party.has(p) {
        return Ok(());
    }
    if c.journey.vitae.is_none() {
        c.journey.vitae = Some(vampire());
    }
    let story = &mut c.journey.story;
    match p {
        Person::Christof => {}
        Person::Wilhem => c.recruit_wilhem(),
        Person::Serena => {
            story.north.shem = crate::gate::chronicle::Shem::Garinol;
            c.recruit_serena();
        }
        Person::Erik => {
            story.chantry.erik = true;
            c.recruit_erik();
        }
        Person::Pink => c.recruit_pink(),
        Person::Lily => c.recruit_lily(),
        Person::Samuel => {
            story.ny.ambush = true;
            story.floors.entry(93).or_default().defeated = vec![0, 1, 2];
            c.recruit_samuel();
        }
    }
    if c.party.has(p) {
        Ok(())
    } else if p == Person::Lily && !c.party.has(Person::Pink) {
        Err("Lily comes only with Pink, so name Pink first".into())
    } else {
        Err(format!("{} cannot join, the company is full", p.name()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_scripted_chapter_is_a_resumable_checkpoint() {
        for n in [6, 34, 40, 75, 93, 106] {
            let c = chapter(n).unwrap();
            assert_eq!(c.journey.room, prague::Room::Place(n));
            assert!(c.valid());
        }
    }
    #[test]
    #[ignore = "rebuilds the whole journey for every chapter"]
    fn every_advertised_chapter_loads_and_round_trips() {
        let mut missing = vec![];
        for n in (0..=u8::MAX).filter(|&n| playable(n)) {
            let Ok(c) = chapter(n) else {
                missing.push(n);
                continue;
            };
            let bytes = serde_json::to_vec(&c).unwrap();
            let copy: Campaign = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(copy.journey.room, prague::Room::Place(n));
            assert!(copy.valid(), "{n}");
            assert_eq!(copy, c, "{n}");
            println!("Chapter {n} restored");
        }
        assert!(
            missing.is_empty(),
            "Missing chapter checkpoints: {missing:?}"
        );
    }
    #[test]
    fn a_company_joins_with_its_own_people() {
        let s = Setup {
            company: vec![Person::Wilhem, Person::Serena, Person::Erik],
            ..Default::default()
        };
        let first = s.first(None).unwrap();
        assert_eq!(first.campaign.party.size(), 4);
        assert!(first.campaign.party.valid(&first.campaign));
        let modern = Setup {
            company: vec![Person::Pink, Person::Lily, Person::Samuel],
            ..Default::default()
        };
        let c = modern.first(None).unwrap().campaign;
        assert!(c.party.valid(&c));
        let alone = Setup {
            company: vec![Person::Lily],
            ..Default::default()
        };
        assert!(alone.first(None).err().unwrap().contains("Pink first"));
    }
    #[test]
    fn some_experience_can_be_saved_with_the_game() {
        let s = Setup {
            xp: 40,
            ..Default::default()
        };
        let c = s.first(None).unwrap().campaign;
        assert!(c.available_xp() >= 40 && c.valid());
        assert_eq!(Setup::default().first(None).unwrap().campaign.xp(), 0);
    }
    #[test]
    fn a_save_is_copied_and_the_original_stays_as_it_was() {
        let dir = std::env::temp_dir().join(format!("vtm-ui-script-{}", std::process::id()));
        let profile = dir.join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        let file = dir.join("mine.json");
        Campaign::default().with_finds(77).save(&file).unwrap();
        let before = std::fs::read(&file).unwrap();
        let s = Setup {
            start: Start::Save(file.display().to_string()),
            ..Default::default()
        };
        assert_eq!(s.first(Some(&profile)).unwrap().campaign.loot_seed, 77);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert!(profile.join("ui-script-save.json").exists());
        assert!(s.first(None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn settings_go_along_as_copies() {
        let dir = std::env::temp_dir().join(format!("vtm-ui-wishes-{}", std::process::id()));
        let (mine, profile) = (dir.join("mine"), dir.join("profile"));
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::create_dir_all(&profile).unwrap();
        let s = Setup {
            settings: Some(mine.display().to_string()),
            ..Default::default()
        };
        assert!(
            s.first(Some(&profile))
                .err()
                .unwrap()
                .contains("no settings")
        );
        std::fs::write(mine.join("interface.json"), r#"{"rows":4}"#).unwrap();
        s.first(Some(&profile)).unwrap();
        assert_eq!(Settings::load(Some(&profile)).rows, 4);
        assert!(s.first(None).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
