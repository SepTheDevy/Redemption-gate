//! Exercise the real load menu on a copy. Never point a writer at the
//! original profile, even when the source is a manual mid-combat turn.
use super::*;
use crate::gate::ui::window::Win;

/// The choice that a fallen boss left opens by itself on the next frame.
fn trophy_waits(g: &Gate) -> bool {
    let mut piles = g.campaign.ground.iter();
    piles.any(|p| {
        let first = p.pieces.0.first();
        p.one && p.here(&g.campaign) && first.is_some_and(|f| !g.shelf.offered.contains(&f.mark))
    })
}
fn paused(g: &Gate) -> bool {
    g.panel == Panel::Menu || g.new_screen() && g.ui.windows.open(Win::Pause)
}

pub(super) struct LoadCheck {
    path: PathBuf,
    preview: bool,
    source: PathBuf,
    index: usize,
    step: u8,
    items: bool,
    bones: bool,
    sizes: bool,
    supply: (u16, u8),
}

impl LoadCheck {
    pub(super) fn stage(
        args: &[String],
        saves: &mut Option<PathBuf>,
    ) -> Result<Option<Self>, String> {
        let Some(n) = args.iter().position(|a| a == "--turn-test") else {
            return Ok(None);
        };
        let src = args.get(n + 1).ok_or("Pass a source turn")?;
        let root = saves.as_ref().ok_or("No test profile")?;
        let preview = args.iter().any(|a| a == "--preview-test");
        let primary = root.join("PragueSaves");
        let dir = if preview {
            root.join("Playtest/PragueSaves")
        } else {
            primary.clone()
        };
        for p in [&primary, &dir] {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        if preview {
            // Make an overwrite visible even when the preview holds an autosave.
            Campaign::default()
                .with_finds(37)
                .save(&primary.join("autosave.json"))?;
        }
        let source = Path::new(src);
        let (index, name) = if !preview && args.iter().any(|a| a == "--with-profile") {
            // Stage the actual slot layout. Testing every manual save as Slot 1
            // hides collisions with an older save in that position.
            let folder = source.parent().ok_or("Missing source profile")?;
            let index = resume::SLOTS
                .iter()
                .position(|name| source.ends_with(name))
                .ok_or("Expected a named save in the source profile")?;
            if index > 5 {
                return Err("Use an autosave, quicksave or manual slot".into());
            }
            for name in ["interface.json", "controls.json"] {
                let from = folder.join(name);
                if from.is_file() {
                    std::fs::copy(from, dir.join(name)).map_err(|e| e.to_string())?;
                }
            }
            for name in resume::SLOTS {
                let sibling = folder.join(name);
                if sibling.is_file() && sibling != source {
                    std::fs::copy(sibling, dir.join(name)).map_err(|e| e.to_string())?;
                }
            }
            (index, resume::SLOTS[index])
        } else if Campaign::read(source).is_ok() {
            (0, "autosave.json")
        } else {
            (2, "manual-1.json")
        };
        let path = dir.join(name);
        std::fs::copy(src, &path).map_err(|e| e.to_string())?;
        *saves = Some(primary);
        Ok(Some(Self {
            path,
            preview,
            source: PathBuf::from(src),
            index,
            step: 0,
            items: args.iter().any(|a| a == "--items-test"),
            bones: args.iter().any(|a| a == "--bone-test"),
            sizes: args.iter().any(|a| a == "--hud-test"),
            supply: (0, 0),
        }))
    }

    fn check_flask(&self, g: &Gate) -> Result<(), String> {
        let n = g
            .hud
            .cells()
            .filter(|(_, c, _)| c.lane == bar::ITEMS && c.tile == bar::Tile::Use(Item::Flask))
            .count();
        let actual = (
            g.campaign.bag.count(Item::Flask),
            g.campaign.vitae().unwrap().pool,
        );
        if actual != self.supply || n != usize::from(actual.0 > 0) {
            return Err(format!(
                "Expected {:?} but found {actual:?}, {n} flasks on tray",
                self.supply
            ));
        }
        Ok(())
    }

    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        shot: &mut Option<String>,
    ) -> Result<bool, String> {
        if t < 4 {
            return Ok(false);
        }
        match self.step {
            0 => click_action(g, input, Action::Open(Panel::Saves), t)?,
            1 if g.new_screen() => {
                if !g.ui.windows.open(Win::Saves) {
                    return Err("Load game did not open the save list".into());
                }
                g.settle_slots();
                if self.preview {
                    let slots = &g.desk.slots;
                    if slots.get(0).is_none_or(|s| s.damaged.is_some())
                        || slots.saves.len() != 1
                        || g.hud.browsing_playtest
                    {
                        return Err("Preview merged into regular campaign".into());
                    }
                    click_spot(g, input, "Button(Other(7518))", t)?;
                }
            }
            2 if g.new_screen() => {
                g.settle_slots();
                let slot = g.desk.slots.get(self.index).ok_or_else(|| {
                    format!("Missing slot {}. {}", self.index, g.desk.slots.notice)
                })?;
                if let Some(why) = &slot.damaged {
                    return Err(format!("Damaged save {}. {why}", slot.title()));
                }
                if g.hud.browsing_playtest != self.preview
                    || script::place(g, "Button(Other(7500))").is_ok()
                {
                    return Err("Title should offer a read-only save list".into());
                }
                let row = format!("Row(Saves,{})", self.index);
                if script::place(g, &row).is_err() {
                    // A tall preview can leave only two rows in sight. Use
                    // the list's own keyboard navigation to bring this save in.
                    let list = &g.desk.slots.saves;
                    let at = |i| list.iter().position(|s| s.slot == i);
                    let chosen = g.ui.screen.windows.saves.chosen;
                    let current = chosen.and_then(at).unwrap_or_default();
                    let wanted = at(self.index).ok_or("Save left the list")?;
                    if t > 48 {
                        let shown: Vec<_> = g.ui.spots.iter().take(30).map(|s| s.id).collect();
                        return Err(format!(
                            "Missing {row}, chosen {chosen:?}, controls {shown:?}"
                        ));
                    }
                    if current != wanted && t.is_multiple_of(3) {
                        press(input, if current < wanted { Dik::DOWN } else { Dik::UP }, t);
                    }
                    return Ok(false);
                }
                click_spot(g, input, &row, t)?;
                *shot = Some("turn-list".into());
            }
            3 if g.new_screen() => {
                if g.ui.screen.windows.saves.chosen != Some(self.index) {
                    return Err(format!("Wrong row selected for slot {}", self.index));
                }
                click_spot(g, input, "Button(Other(7510))", t)?;
            }
            4 if g.new_screen() && g.startup && t < 48 => return Ok(false),
            1 if self.preview => {
                if !g.hud.slots.first().is_some_and(|s| s.loadable)
                    || g.hud.slots.iter().skip(1).any(|s| s.occupied)
                    || g.hud.browsing_playtest
                {
                    return Err("Preview merged into regular campaign".into());
                }
                click_action(g, input, Action::BrowsePlaytest, t)?;
            }
            1 => {
                if g.hud.playtest.is_some() {
                    return Err("Unexpected second profile".into());
                }
            }
            2 => {
                if g.hud.browsing_playtest != self.preview
                    || !g.hud.slots.get(self.index).is_some_and(|s| s.loadable)
                    || g.hud
                        .regions()
                        .any(|(_, a)| matches!(a, Action::WriteSlot(_)))
                {
                    return Err("Turn not available for read-only import".into());
                }
                *shot = Some("turn-list".into());
            }
            3 => click_action(g, input, Action::ReadSlot(self.index), t)?,
            4 => {
                if self.index == 0 {
                    let mut original = Campaign::read(&self.path)?;
                    g.catch_up(&mut original);
                    let mut expected = original.clone();
                    g.check_loaded_scene(&mut expected)?;
                    let mut kept = g.checkpoint.clone();
                    g.catch_up(&mut kept);
                    for (was, is) in [(&original, &kept), (&expected, &g.snapshot())] {
                        if was != is {
                            let [a, b] = [was, is].map(|c| serde_json::to_value(c).unwrap());
                            let why = differs(&a, Some(&b));
                            return Err(format!("The checkpoint changed during load. {why}"));
                        }
                    }
                } else {
                    g.verify_quick_restore(&self.path)?;
                }
                if g.startup || g.panel != Panel::World {
                    return Err("Menu retained focus".into());
                }
                *shot = Some("turn-restored".into());
            }
            5 if g.cinematic() => {
                // Location autosaves can lead straight into a scripted greeting.
                // Exercise the greeting on the disposable profile. A story
                // choice owns input until answered, Esc only skips lines.
                if g.story.talk.as_ref().is_some_and(|talk| talk.waiting) {
                    click_action(g, input, Action::Answer(0), t)?;
                } else if t.is_multiple_of(3) {
                    press(input, Dik::ESCAPE, t);
                }
                return Ok(false);
            }
            5 if self.bones => {
                if g.campaign.level().fallen.is_empty() && g.nearby_dead().is_empty() {
                    return Err("No bodies to check".into());
                }
                // Her own portrait offers no change of lead.
                if g.campaign.party.lead != Person::Serena {
                    click_action(g, input, Action::Focus(Person::Serena), t)?;
                }
            }
            6 if self.bones => {
                if g.campaign.party.lead != Person::Serena {
                    return Err("Could not take control of Serena".into());
                }
                if position(g, Action::Blood(vitae::Power::Hordes)).is_err() {
                    click_action(g, input, Action::Tab(bar::POWERS), t)?;
                }
            }
            7 if self.bones => {
                let (x, y) = position(g, Action::Blood(vitae::Power::Hordes))?;
                input.inject(Injection::MouseMove { x, y }, t);
            }
            8..=12 if self.bones => {
                if self.step == 10 {
                    *shot = Some("bone-path-hover".into());
                }
                if self.step == 12 {
                    println!(
                        "Focus {:?} cursor {:?} over {:?} dots {} targets {}.",
                        g.hero().at,
                        input.cursor(),
                        g.hud.hit(input.cursor()),
                        g.campaign.has_dots(training::BONE),
                        g.hud.views.bones.len()
                    );
                    if g.hud.views.bones.is_empty() {
                        return Err(format!(
                            "Hordes has no visible bodies on hover, {} in range",
                            g.nearby_dead().len()
                        ));
                    }
                    *shot = Some("bone-path-targets".into());
                }
            }
            13..=43 if self.bones => {
                if g.servants(Person::Serena) == 0 && self.step % 5 == 3 {
                    click_action(g, input, Action::Blood(vitae::Power::Hordes), t)?;
                }
                if self.step == 23 {
                    *shot = Some("bone-path-rise".into());
                }
            }
            44 if self.bones => {
                if g.servants(Person::Serena) == 0 {
                    return Err(format!("No servant was raised. {}", g.note));
                }
                let c = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if c.level().defeated != g.campaign.level().defeated
                    || c.level().fallen != g.campaign.level().fallen
                    || c.journey.story.mortis != g.campaign.journey.story.mortis
                {
                    return Err("The Bone Path did not persist".into());
                }
                println!(
                    "Verified {} saved bodies and {} raised by Serena through the hotbar in {}.",
                    c.level().fallen.len(),
                    g.servants(Person::Serena),
                    c.title()
                );
                *shot = Some("bone-path-servant".into());
            }
            45 if self.bones => return Ok(true),
            5 => press(input, Dik::ESCAPE, t),
            6 => {
                if !paused(g) {
                    return Err("Pause lost after loading".into());
                }
                *shot = Some("turn-pause".into());
            }
            7..=19 if self.sizes => {
                let edit = |index, step| Action::Adjust(Adjust::Pixels(index, step));
                match self.step {
                    7 => click_action(g, input, Action::Open(Panel::Options), t)?,
                    8 => click_action(g, input, Action::Open(Panel::Display), t)?,
                    9 => click_action(g, input, Action::Open(Panel::HudSize), t)?,
                    10 => click_action(g, input, Action::Adjust(Adjust::ResetSizes), t)?,
                    11 => click_action(g, input, edit(1, 10), t)?,
                    12 => {
                        if g.settings.text_size != 110 || !g.hud.places.is_empty() {
                            return Err("Text size step or preview capture".into());
                        }
                        press(input, Dik::LEFT, t);
                    }
                    13 => {
                        if g.settings.text_size != 100 {
                            return Err("Arrow resize".into());
                        }
                        let (x, y) = position(g, edit(1, 10))?;
                        input.inject(Injection::MouseMove { x, y }, t);
                        input.inject(Injection::Wheel { notches: 1 }, t);
                    }
                    14 => {
                        if g.settings.text_size != 110 {
                            return Err("Wheel resize".into());
                        }
                        *shot = Some("hud-sizes".into());
                    }
                    15 => {
                        let saved = Settings::load(g.saves.as_deref());
                        if saved.text_size != 110 || saved.slots != g.settings.slots {
                            return Err("HUD preferences did not survive load".into());
                        }
                        click_action(g, input, Action::Close, t)?;
                    }
                    16..=18 => {
                        if g.panel
                            != [Panel::Display, Panel::Options, Panel::Menu]
                                [(self.step - 16) as usize]
                        {
                            return Err("HUD Back did not restore its parent".into());
                        }
                        press(input, Dik::ESCAPE, t);
                    }
                    _ => {
                        if g.panel != Panel::World {
                            return Err("HUD menu did not resume".into());
                        }
                        park(g, input, (552, 412), t);
                        *shot = Some("hud-restored".into());
                        println!(
                            "Interface sizes verified. Steps, wheel, arrows, save, reset and Back."
                        );
                    }
                }
            }
            7 => press(input, Dik::ESCAPE, t),
            8 if self.items => {
                let inv = g.campaign.bag.count(Item::Flask);
                let v = g
                    .campaign
                    .vitae()
                    .ok_or("Need a vampire for the item test")?;
                if inv == 0 || v.pool >= v.limits().0 || g.settings.tab != 0 {
                    return Err(
                        "Use a missing-blood profile with Vitae on the combined tray".into(),
                    );
                }
                self.supply = (inv, v.pool);
                self.check_flask(g)?;
                *shot = Some("items-before".into());
            }
            9 if self.items => click_action(g, input, Action::Item(Item::Flask), t)?,
            10 if self.items => {
                self.supply.0 -= 1;
                self.supply.1 += 1;
                self.check_flask(g)?;
                *shot = Some("items-after".into());
            }
            11 if self.items => keypress(g, input, Bind::QuickSave, t),
            12 if self.items => keypress(g, input, Bind::QuickLoad, t),
            8 if self.preview => {
                if g.panel != Panel::World || g.startup {
                    return Err("Preview did not return to the game".into());
                }
                keypress(g, input, Bind::QuickSave, t);
            }
            9 if self.preview => {
                saver::flush();
                if !g.saves.as_ref().unwrap().join("quick.json").is_file()
                    || self.path.with_file_name("quick.json").exists()
                {
                    return Err("New progress went to the wrong profile".into());
                }
                keypress(g, input, Bind::QuickLoad, t);
            }
            _ => {
                if self.items {
                    g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
                    self.check_flask(g)?;
                    if std::fs::read(&self.path).ok() != std::fs::read(&self.source).ok() {
                        return Err("Manual save changed during the item test".into());
                    }
                    *shot = Some("items-loaded".into());
                    println!(
                        "Items verified, {} Vitae left, blood {}, one click and a reload.",
                        self.supply.0, self.supply.1
                    );
                }
                if self.preview {
                    g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
                    let bytes = |p: &Path| std::fs::read(p).map_err(|e| e.to_string());
                    if bytes(&self.path)? != bytes(&self.source)? {
                        return Err("Loading the preview changed its original slot".into());
                    }
                    if Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?
                        != Campaign::default().with_finds(37)
                    {
                        return Err("Preview overwrote the regular autosave".into());
                    }
                    println!(
                        "Saved to My Saves and reloaded. Playtest slot and regular autosave unchanged."
                    );
                }
                if g.panel != Panel::World || g.startup || paused(g) {
                    return Err("Could not resume turn".into());
                }
                if self.preview && g.saves.as_ref().unwrap().join("manual-1.json").exists() {
                    return Err("Loading a preview silently copied a slot".into());
                }
                println!(
                    "Verified saved turn in {} via Load My Saves ({}), playtest {}, pause and resume.",
                    g.campaign.title(),
                    resume::SLOTS[self.index],
                    self.preview
                );
                return Ok(true);
            }
        }
        self.step += 1;
        Ok(false)
    }
}

/// Test focus at a real decision point after each kind of transition. A
/// movie can lead directly into dialogue, then combat before control returns.
#[derive(Default)]
pub(super) struct Focus {
    checked: std::collections::BTreeSet<&'static str>,
    pending: std::collections::BTreeSet<&'static str>,
    previous: Option<prague::Room>,
    step: Option<Probe>,
}

enum Probe {
    Pause(String),
    Resume(String, Box<Campaign>),
    World(String),
}

impl Focus {
    pub(super) fn check(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        use prague::Room::*;
        let room = g.campaign.journey.room;
        let mut mark = |kind| {
            if !self.checked.contains(kind) {
                self.pending.insert(kind);
            }
        };
        if self.previous.replace(room).is_some_and(|p| p != room) {
            mark("door");
        }
        if g.playing_intro() {
            mark(match room {
                Patrol => "sunset",
                Refuge => "embrace",
                Place(43) => "sunrise",
                Place(74) => "awakening",
                Place(92) => "New-York",
                _ => "film",
            });
        } else if g.story.talk.is_some() {
            mark("dialogue");
        } else if g.cinematic() {
            mark("scene");
        } else if matches!(g.phase, Phase::Player | Phase::React) {
            mark("combat");
        }
        let name = match self.step.take() {
            Some(Probe::Pause(tags)) if paused(g) => {
                self.step = Some(Probe::Resume(tags.clone(), Box::new(g.snapshot())));
                format!("pause-{tags}")
            }
            Some(Probe::Resume(tags, held)) if paused(g) && g.snapshot() == *held => {
                let close = if g.new_screen() {
                    Action::Ui(ui::Order::Close(Win::Pause))
                } else {
                    Action::Close
                };
                click_action(g, input, close, t)?;
                self.step = Some(Probe::World(tags.clone()));
                format!("resume-{tags}")
            }
            Some(Probe::World(tags)) if g.panel == Panel::World && !paused(g) && !blank(g) => {
                println!(
                    "Input restored after {tags} in {}. Pause held the party and Resume returned to the HUD.",
                    g.campaign.title()
                );
                return Ok(None);
            }
            Some(Probe::Resume(_, held)) => {
                let before = serde_json::to_value(&*held).map_err(|e| e.to_string())?;
                let after = serde_json::to_value(g.snapshot()).map_err(|e| e.to_string())?;
                return Err(format!(
                    "Pause changed state in {} ({:?}): {}",
                    g.campaign.title(),
                    g.panel,
                    differs(&before, Some(&after))
                ));
            }
            Some(Probe::World(_)) => {
                return Err(format!(
                    "Resume did not restore the world in {}: {:?}",
                    g.campaign.title(),
                    g.panel
                ));
            }
            Some(Probe::Pause(_)) => {
                return Err(format!(
                    "Lost focus or advanced during pause in {}: {:?}, window {:?}, question {}, menu {}, typing {}",
                    g.campaign.title(),
                    g.panel,
                    g.ui.windows.front(),
                    g.ui.ask.is_some(),
                    g.ui.menu.is_some(),
                    g.ui.focus.is_some(),
                ));
            }
            None if self.pending.is_empty()
                || t < 4
                || g.startup
                || g.cinematic()
                || g.story.threshold_ms > 0
                || g.shown_panel() != Panel::World
                || g.new_screen() && (g.ui.windows.any() || g.ui.ask.is_some())
                || g.phase != Phase::Explore
                || !g.ready()
                || !g.action_free()
                || trophy_waits(g) =>
            {
                return Ok(None);
            }
            None => {
                let tags = self.pending.iter().copied().collect::<Vec<_>>().join("-");
                self.checked.append(&mut self.pending);
                self.step = Some(Probe::Pause(tags.clone()));
                press(input, Dik::ESCAPE, t);
                format!("open-{tags}")
            }
        };
        Ok(Some(name))
    }
    pub(super) fn finish(&self) -> Result<(), String> {
        for key in [
            "door",
            "combat",
            "dialogue",
            "sunset",
            "embrace",
            "sunrise",
            "awakening",
            "New-York",
        ] {
            if !self.checked.contains(key) {
                return Err(format!("No focus check after {key}"));
            }
        }
        if self.step.is_some() {
            return Err("Incomplete pause check".into());
        }
        Ok(())
    }
}
