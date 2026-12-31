//! An isolated walk from the title, using only real actions and input events.
//! --tour-test also visits the optional streets, trades and returns to town.
use super::*;
use crate::gate::prague::{Room, Visit, dialogue::Cue};
use Room::*;

const COMBAT_MENU_STEPS: u8 = 21;

#[derive(Default)]
pub(super) struct JourneyCheck {
    pub enabled: bool,
    pub bare: bool,
    pub torch_complete: bool,
    pub tour: bool,
    pub alternate: bool,
    pub listen: bool,
    stage: usize,
    answered: usize,
    retries: u8,
    save: Option<Vec<u8>>,
    restored: bool,
    pub(super) checked_mines: bool,
    returning: bool,
    sold: bool,
    town_save: u8,
    wake_frames: u32,
    light_step: u8,
    light_turn: Option<Vec<u8>>,
    lines: std::collections::BTreeSet<String>,
}

impl Check {
    pub(super) fn story_input(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        self.redraw = true;
        let s = &mut self.story;
        let room = g.campaign.journey.room;
        let visit = g.campaign.journey.clone();
        let once =
            |seen: &mut std::collections::BTreeSet<String>, key: &str| seen.insert(key.into());
        let take = |key: &str| Ok(Some(key.to_owned()));
        let click = |input: &mut Input, a| click_action(g, input, a, t);
        let key = |input: &mut Input, k| keypress(g, input, k, t);
        if g.cinematic() {
            if g.story.film.is_some() {
                let ms = g.story.elapsed;
                if ms > 0 && g.sound.recording && g.story.voice.is_none() {
                    return Err("The opening soundtrack did not start".into());
                }
                self.redraw = false;
                if ms >= 11000 && once(&mut self.shots, "opening") {
                    return take("opening");
                }
                if ms >= 43000 && once(&mut self.shots, "opening-battle") {
                    return take("opening-battle");
                }
                if ms >= 105000 && once(&mut self.shots, "opening-convent") {
                    return take("opening-convent");
                }
                if s.alternate && ms > 11000 {
                    press(input, Dik::ESCAPE, t);
                } else if !s.listen && ms > 43500 {
                    press(input, Dik::SPACE, t);
                }
                return Ok(None);
            }
            if g.story.view != 0 {
                self.redraw = false;
                let label = format!("camera-{}", g.story.view);
                if g.story.elapsed > 900 && once(&mut self.shots, &label) {
                    return take(&label);
                }
                if g.story.view == 2 {
                    for ms in [2500, 3600, 5000, 6000, 6700, 7300] {
                        let label = format!("awake-{ms}");
                        if g.story.elapsed >= ms && once(&mut self.shots, &label) {
                            return take(&label);
                        }
                    }
                }
                return Ok(None);
            }
            if let Some(talk) = &g.story.talk {
                if !talk.delay && !talk.waiting && !talk.voiced {
                    return Err(format!(
                        "Dialogue stream unavailable in {:?} line {} ({})",
                        talk.cue, talk.line, talk.speaker
                    ));
                }
                let cue = talk.cue;
                let name = format!("talk-{cue:?}-{}", talk.line);
                if talk.waiting {
                    let pick = match cue {
                        Cue::Recovery => usize::from(s.alternate),
                        Cue::Smith => [1, 2, 1][s.answered],
                        _ => return Err(format!("Unexpected dialogue choice {cue:?}")),
                    };
                    let label = format!("answer-{cue:?}-{}", s.answered);
                    if once(&mut self.shots, &label) {
                        return take(&label);
                    }
                    if cue == Cue::Smith {
                        s.answered += 1;
                    }
                    if s.alternate {
                        press(input, Dik(Dik::KEY1.0 + pick as u8), t);
                    } else {
                        click(input, Action::Answer(pick))?;
                    }
                    return Ok(None);
                }
                if !talk.delay && s.lines.insert(name.clone()) {
                    println!("Playing {name} with {} ms remaining", talk.timer);
                    return take(&name);
                }
                self.redraw = false;
                if !s.listen && !talk.delay {
                    if cue == Cue::Smith || (s.alternate && cue == Cue::Recovery) {
                        press(input, Dik::ESCAPE, t);
                    } else {
                        press(input, Dik::SPACE, t);
                    }
                }
                return Ok(None);
            }
            if let Some(v) = g.story.shop {
                let label = format!("shop-{v:?}");
                if once(&mut self.shots, &label) {
                    return take(&label);
                }
                let b = &g.campaign.bag;
                match v {
                    Visit::Smith if !s.sold && b.count(Item::Helm) == 0 => {
                        click(input, Action::Trade(1, false))?
                    }
                    Visit::Smith if !s.sold => {
                        s.sold = true;
                        click(input, Action::Trade(1, true))?;
                    }
                    Visit::Smith if b.count(Item::Shield) == 0 => {
                        click(input, Action::Trade(0, false))?
                    }
                    Visit::Smith if b.wealth() != 8 || b.count(Item::Helm) != 0 => {
                        return Err("Smith balance failed".into());
                    }
                    Visit::Unorna if b.count(Item::Elixir) == 4 => {
                        click(input, Action::Trade(1, false))?
                    }
                    Visit::Unorna if b.wealth() != 0 => {
                        return Err("Apothecary balance failed".into());
                    }
                    _ => click(input, Action::Close)?,
                }
            }
            return Ok(None);
        }
        if g.phase == Phase::Ally {
            let a = g.ally.as_ref().ok_or("Missing torch bearer")?;
            if room != Night || g.torch_slot().is_none() || a.acted {
                return Err("Invalid torch turn".into());
            }
            if a.swinging() && g.timer <= 300 && once(&mut self.shots, "torch-strike") {
                return take("torch-strike");
            }
            if !a.swinging()
                && matches!(
                    g.pop,
                    Some(Pop {
                        kind: PopKind::Fire,
                        remaining: 1150,
                        ..
                    })
                )
            {
                let burned = g.units[1..].iter().map(|u| u.f.aggravated).sum::<u8>();
                if burned == 0 || g.hero().f.aggravated != 0 {
                    return Err("Torch contact failed to mark a ghoul's track".into());
                }
                println!(
                    "Round {}. Torch hit at {:?}. {} aggravated in the hall. Christof {:?}.",
                    g.round,
                    a.at,
                    burned,
                    g.hero().f.weapon
                );
                if once(&mut self.shots, "torch-hit") {
                    return take("torch-hit");
                }
            }
            // Draw the swing at native frame boundaries for the weapon and
            // character poses, without simulating any extra player input.
            return Ok(None);
        }
        if g.walk.is_some() || g.timer > 0 {
            self.redraw = false;
            return Ok(None);
        }
        if room == Night {
            if s.wake_frames == 0 {
                if g.campaign.bag.count(Item::Sword) != 0
                    || g.hero().f.weapon != Weapon::Unarmed
                    || g.hero().f.wounds != 1
                    || g.units.len() != 3
                    || g.ally.is_none()
                    || g.units[1..].iter().any(|u| {
                        u.f.track != HealthTrack::Extra || u.role != Role::Convent || u.blood > 0
                    })
                {
                    return Err("Opening gear or population differs".into());
                }
                println!("Opening verified. Wounded and unarmed with two convent Szlachta.");
            }
            s.wake_frames += 1;
            if s.wake_frames > 1500 {
                return Err(format!(
                    "Stalled in the convent. {:?} {:?} {}",
                    g.phase,
                    g.shown_panel(),
                    g.note
                ));
            }
            if s.bare
                && (visit.sword
                    || g.hero().f.weapon != Weapon::Unarmed
                    || g.campaign.bag.count(Item::Sword) != 0)
            {
                return Err("Unarmed route picked up a sword".into());
            }
            if t < 3 || blank(g) {
                return Ok(None);
            }
            if g.phase == Phase::Defeat {
                if once(&mut self.shots, "convent-defeat") {
                    return take("convent-defeat");
                }
                s.retries += 1;
                if s.retries > 12 {
                    return Err("Too many retries at the convent".into());
                }
                key(input, Bind::Retry);
                return Ok(None);
            }
            if g.phase == Phase::Explore {
                if !visit.sword {
                    if once(&mut self.shots, "bedside") {
                        return take("bedside");
                    }
                    if s.bare {
                        // The normal quest guide takes the sword. Use the actual
                        // map and walk past it towards an attacker instead. The
                        // map shows him only once he is in sight.
                        if g.shown_panel() == Panel::Map {
                            let i = (1..g.units.len())
                                .find(|&i| g.units[i].alive())
                                .ok_or("Missing foe")?;
                            let shown = Action::Target(i);
                            if zone(g, shown).is_some() {
                                click(input, shown)?;
                            } else {
                                click_map(g, input, g.units[i].at, t)?;
                            }
                        } else {
                            key(input, Bind::Map);
                        }
                    } else if s.alternate {
                        key(input, Bind::Route);
                    } else {
                        let index = g
                            .sites
                            .iter()
                            .position(|s| s.kind == SiteKind::Prague(Visit::Sword))
                            .ok_or("Missing sword")?;
                        click(input, Action::Site(index))?;
                    }
                } else {
                    if g.campaign.bag.count(Item::Sword) != 1 || g.hero().f.weapon != Weapon::Sword
                    {
                        return Err("Broadsword failed to equip".into());
                    }
                    if once(&mut self.shots, "convent-armed") {
                        return take("convent-armed");
                    }
                    key(input, Bind::Route);
                }
                return Ok(None);
            }
            if s.bare
                && s.light_step < COMBAT_MENU_STEPS
                && matches!(g.phase, Phase::Player | Phase::React)
            {
                let edit = |input: &mut Input, action| click(input, Action::Light(action));
                let natural = lighting::Look::natural(true);
                if s.light_step != 0 && s.light_turn.as_ref() != Some(&g.turn_snapshot()?) {
                    return Err(format!(
                        "Pause or lighting controls changed a turn at step {}",
                        s.light_step
                    ));
                }
                let step = s.light_step;
                s.light_step += 1;
                match step {
                    0 => {
                        s.light_turn = Some(g.turn_snapshot()?);
                        key(input, Bind::LightLab);
                        return take("light-in-combat");
                    }
                    1 if g.lab.preview => edit(input, lighting::Edit::Preset(2))?,
                    2 if g.lab.preview && g.look() != natural => {
                        key(input, Bind::QuickSave);
                        press(input, Dik::SPACE, t);
                    }
                    3 if g.lab.preview && !g.lab.compare => press(input, Dik::ESCAPE, t),
                    4 if !g.lab.preview
                        && g.look() == natural
                        && g.shown_panel() == Panel::World =>
                    {
                        press(input, Dik::ESCAPE, t)
                    }
                    5 if g.shown_panel() == Panel::Menu => {
                        edit(input, lighting::Edit::Open)?;
                    }
                    6 if g.lab.preview => edit(input, lighting::Edit::Original)?,
                    7 if g.lab.preview && !g.look().enabled => edit(input, lighting::Edit::Close)?,
                    8 if !g.lab.preview
                        && g.shown_panel() == Panel::Menu
                        && g.look() == natural =>
                    {
                        click(input, Action::Close)?
                    }
                    9 if !g.lab.preview && g.shown_panel() == Panel::World => {
                        press(input, Dik::ESCAPE, t)
                    }
                    10 if g.shown_panel() == Panel::Menu => {
                        click(input, Action::Open(Panel::ReturnToTitle))?
                    }
                    11 if g.shown_panel() == Panel::ReturnToTitle => press(input, Dik::ESCAPE, t),
                    12 if g.shown_panel() == Panel::Menu => {
                        click(input, Action::Open(Panel::Quit))?
                    }
                    13 if g.shown_panel() == Panel::Quit => press(input, Dik::ESCAPE, t),
                    14 if g.shown_panel() == Panel::Menu => {
                        click(input, Action::Open(Panel::Options))?
                    }
                    15 if g.shown_panel() == Panel::Options => {
                        click(input, Action::Open(Panel::Audio))?
                    }
                    16 if g.shown_panel() == Panel::Audio => press(input, Dik::ESCAPE, t),
                    17 if g.shown_panel() == Panel::Options => {
                        click(input, Action::Open(Panel::Keys))?
                    }
                    18 if g.shown_panel() == Panel::Keys => press(input, Dik::ESCAPE, t),
                    19 if g.shown_panel() == Panel::Options => {
                        press(input, Dik::ESCAPE, t);
                        press(input, Dik::ESCAPE, t);
                    }
                    20 if !g.lab.preview && g.shown_panel() == Panel::World => {
                        println!(
                            "Combat unchanged across Main Menu and Quit cancellation, sound, controls and Esc to resume."
                        );
                        println!(
                            "Lighting review via F7 and pause menu preserved the exact combat turn and restored both drafts."
                        );
                        return take("light-resumed");
                    }
                    _ => {
                        return Err(format!(
                            "Pause or lighting control failed at step {step}, panel {:?}, preview {}",
                            g.shown_panel(),
                            g.lab.preview
                        ));
                    }
                }
                return Ok(None);
            }
            if !s.restored
                && matches!(g.phase, Phase::Player | Phase::React)
                && g.shown_panel() == Panel::World
                && (!s.bare || self.shots.contains("torch-hit"))
            {
                if let Some(saved) = &s.save {
                    if g.history.first().map(String::as_str) == Some("Saved turn restored.") {
                        let now = g.turn_snapshot()?;
                        if saved != &now {
                            let why = differs::turns(saved, &now);
                            return Err(format!("Convent turn changed on reload. {why}"));
                        }
                        s.restored = true;
                        println!("Restored the convent turn, Anezka and Christof's gear.");
                    } else {
                        key(input, Bind::QuickLoad);
                    }
                } else {
                    s.save = Some(g.turn_snapshot()?);
                    key(input, Bind::QuickSave);
                }
                return Ok(None);
            }
            if let Panel::Examine(i) = g.shown_panel() {
                if g.units[i].role != Role::Convent {
                    return Err("Examined the wrong convent actor".into());
                }
                if once(&mut self.shots, "sheet-Convent") {
                    return take("sheet-Convent");
                }
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            if s.restored
                && g.shown_panel() == Panel::World
                && g.target.is_some()
                && g.phase == Phase::Player
                && !self.shots.contains("sheet-Convent")
            {
                key(input, Bind::Examine);
                return Ok(None);
            }
            let label = format!("convent-{:?}", g.phase);
            if once(&mut self.shots, &label) {
                return take(&label);
            }
            if let Panel::Targeting(..) = g.shown_panel() {
                key(input, Bind::Proceed);
                return Ok(None);
            }
            if s.tour && s.retries == 0 {
                press(input, Dik::SPACE, t);
                return Ok(None);
            }
            // Whoever fell back too far is a target for the next round.
            if g.phase == Phase::Player && g.note.starts_with("Out of reach") {
                press(input, Dik::SPACE, t);
                return Ok(None);
            }
            match g.phase {
                Phase::Player if g.hero().acted => press(input, Dik::SPACE, t),
                Phase::Player if g.rules.grip.is_some() => key(input, Bind::Proceed),
                Phase::Player
                    if g.target.is_some_and(|i| g.range(i) > g.reach(0) + 0.01)
                        && g.remaining > 1. =>
                {
                    key(input, Bind::Slot9)
                }
                Phase::Player if g.usable(Action::Select(Attack::Strike)) => {
                    key(input, Bind::Slot1)
                }
                Phase::Player | Phase::React if g.can_guard(Defense::Parry(0), 0) => {
                    key(input, Bind::Slot7)
                }
                Phase::Player | Phase::React => press(input, Dik::SPACE, t),
                _ => self.redraw = false,
            }
            return Ok(None);
        }
        if room == Recovery {
            return Ok(None);
        }
        let wrong = [
            (visit.oath != Some(!s.alternate), "oath"),
            (visit.night.defeated.len() != 2, "defeated"),
            (visit.xp() != 9, "experience"),
            (g.ally.is_some(), "ally"),
            (!s.restored, "no turn restored"),
            (!self.shots.contains("sheet-Convent"), "no enemy sheet"),
            (s.tour && s.retries == 0, "no retry"),
        ];
        if wrong.iter().any(|w| w.0) {
            let wrong: Vec<_> = wrong.iter().filter(|w| w.0).map(|w| w.1).collect();
            return Err(format!("Invalid result after convent. {wrong:?}"));
        }
        if s.bare {
            if room != Convent
                || s.light_step != COMBAT_MENU_STEPS
                || !self.shots.contains("torch-hit")
                || !self.shots.contains("torch-strike")
                || visit.sword
                || g.campaign.bag.count(Item::Sword) != 1
                || g.hero().f.wounds != 0
            {
                return Err("Unarmed rescue did not hand off to daylight".into());
            }
            s.torch_complete = true;
            println!(
                "Unarmed rescue passed. Both Szlachta defeated, 9 XP, one travelling sword, {} retries.",
                s.retries
            );
            return take("torch-daylight");
        }
        if t < 3 || blank(g) {
            return Ok(None);
        }
        if room == Mines && !s.checked_mines {
            if g.units.len() + g.campaign.waiting() != 32
                || g.campaign.floor != 1
                || !visit.guards
                || g.campaign.total() != 0
                || g.campaign.bag.count(Item::Sword) != 1
                || g.hero().f.wounds != 0
            {
                return Err("Incomplete arrival at Silver Mines I".into());
            }
            if s.tour
                && (!visit.inn
                    || !visit.unorna
                    || !visit.golden
                    || g.campaign.bag.count(Item::Major) != 1
                    || g.campaign.bag.count(Item::Shield) != 1
                    || g.campaign.bag.count(Item::Elixir) != 5)
            {
                return Err("Lost the innkeeper gift, trade or branching story".into());
            }
            if once(&mut self.shots, "arrival") {
                return take("arrival");
            }
            if s.tour && !s.returning {
                let i = g
                    .sites
                    .iter()
                    .position(|s| s.kind == SiteKind::Prague(Visit::Door(EastGate)))
                    .ok_or("No return to Prague")?;
                if g.shown_panel() == Panel::Map {
                    s.returning = true;
                    click(input, Action::Site(i))?;
                } else {
                    key(input, Bind::Map);
                }
                return Ok(None);
            }
            println!(
                "Verified Prague to Silver Mines I. {} decisions, {} convent retries, {} encounters, {} spoken lines.",
                s.answered + 1,
                s.retries,
                visit.night.fights,
                s.lines.len()
            );
            s.checked_mines = true;
            self.scene();
            return Ok(None);
        }
        if g.shown_panel() == Panel::Journal {
            if once(&mut self.shots, "city-journal") {
                return take("city-journal");
            }
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        let name = format!("city-{room:?}");
        if once(&mut self.shots, &name) {
            println!(
                "Reached {room:?} at {:?}, {} XP.",
                g.hero().at,
                g.campaign.xp()
            );
            return take(&name);
        }
        if room == Convent && !self.shots.contains("city-journal") {
            key(input, Bind::Journal);
            return Ok(None);
        }
        if room == OldTown && s.tour && visit.inn && s.town_save < 3 {
            match s.town_save {
                0 => key(input, Bind::QuickSave),
                1 => key(input, Bind::QuickLoad),
                _ => {
                    if g.history.first().map(String::as_str) != Some("Saved turn restored.")
                        || g.campaign.bag.count(Item::Major) != 1
                    {
                        return Err("Town reload lost gift or turn".into());
                    }
                }
            }
            s.town_save += 1;
            return Ok(None);
        }
        use Visit::*;
        let stops = [
            (Convent, Anezka),
            (Convent, Door(OldTown)),
            (OldTown, Knights),
            (OldTown, Stranger),
            (OldTown, Door(Thomas)),
            (Thomas, Archbishop),
            (Thomas, Archbishop),
            (Thomas, Door(OldTown)),
            (OldTown, Door(University)),
            (University, Door(OldTown)),
            (OldTown, Door(Inn)),
            (Inn, Keeper),
            (Inn, Keeper),
            (Inn, Door(OldTown)),
            (OldTown, Door(Smithy)),
            (Smithy, Smith),
            (Smithy, Smith),
            (Smithy, Door(OldTown)),
            (OldTown, Door(Bridge)),
            (Bridge, Door(Hill)),
            (Hill, Door(Bridge)),
            (Bridge, Door(Lane)),
            (Lane, Door(Shop)),
            (Shop, Unorna),
            (Shop, Door(Lane)),
            (Lane, Door(Bridge)),
            (Bridge, Door(OldTown)),
            (OldTown, Door(Convent)),
            (Convent, Door(OldTown)),
            (OldTown, Door(EastGate)),
            (EastGate, Guards),
            (EastGate, Door(Mines)),
            (EastGate, Guards),
            (EastGate, Door(Mines)),
        ];
        if g.shown_panel() != Panel::Map {
            if s.tour || room == OldTown {
                key(input, Bind::Map);
            } else {
                key(input, Bind::Route);
            }
            return Ok(None);
        }
        let name = format!("places-{room:?}");
        if once(&mut self.shots, &name) {
            return take(&name);
        }
        if !s.tour {
            click(input, Action::Route)?;
            return Ok(None);
        }
        let &(expect, dest) = stops.get(s.stage).ok_or("Unexpected stop after Prague")?;
        if expect != room {
            return Err(format!(
                "Wanted {expect:?} for {dest:?}, in {room:?} at {:?} ({})",
                g.hero().at,
                g.note
            ));
        }
        let i = g
            .sites
            .iter()
            .position(|s| s.kind == SiteKind::Prague(dest))
            .ok_or("Missing destination")?;
        println!("Travel {} {room:?} -> {dest:?}", s.stage);
        click(input, Action::Site(i))?;
        s.stage += 1;
        Ok(None)
    }
}
