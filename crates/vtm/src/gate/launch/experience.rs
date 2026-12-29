//! Drive visible controls through the frame loop, with an isolated save folder.
use super::*;
pub(super) const WELCOME: usize = 105;
fn drag(input: &mut Input, (x, y): (i32, i32), down: bool, t: u32) {
    input.inject(Injection::MouseMove { x, y }, t);
    input.inject(
        Injection::MouseButton {
            button: MouseButton::Left,
            down,
        },
        t,
    );
}
fn wheel(g: &Gate, input: &mut Input, k: Dik, n: i32, t: u32) {
    let (x, y) = slot(g);
    input.inject(Injection::MouseMove { x, y }, t);
    input.inject(Injection::Key { dik: k, down: true }, t);
    input.inject(Injection::Wheel { notches: n }, t);
    input.inject(
        Injection::Key {
            dik: k,
            down: false,
        },
        t,
    );
}
fn away(g: &Gate, input: &mut Input, t: u32) {
    park(g, input, (6, 65), t);
}
/// The middle of a slot of the action bar.
fn slot(g: &Gate) -> (i32, i32) {
    middle_of(g, g.hud.cells().next().map_or([639, 634, 0, 0], |c| c.0))
}
fn middle_of(g: &Gate, [x, y, w, h]: [i32; 4]) -> (i32, i32) {
    let (x, y) = g.layout().virtual_point((x + w / 2, y + h / 2));
    (x.round() as i32, y.round() as i32)
}
/// Where a sound slider stands at `level` percent, asked from its own area.
fn slider(g: &Gate, row: usize, level: i32) -> Result<i32, String> {
    const MARGIN: i32 = 10;
    let area = zone(g, Action::Audio(menu::Edit::Slider(row)));
    let [x, _, w, _] = area.ok_or("Missing sound slider")?;
    let x = x + MARGIN + ((w - 2 * MARGIN) * level + 50) / 100;
    Ok(g.layout().virtual_point((x, 0)).0.round() as i32)
}
impl Check {
    /// Replay the current title, including the empty library, modal questions
    /// and return from settings. The legacy fixed coordinates are in welcome_step.
    pub(super) fn current_welcome(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        use ui::window::Win;
        self.redraw = true;
        // Questions open on the frame after the command. Let the title and
        // the next control finish taking focus before pressing it.
        if t < 4 || (g.startup && !t.is_multiple_of(5)) {
            return Ok(None);
        }
        let mut open = |p| click_action(g, input, Action::Open(p), t);
        match self.welcome {
            0 if g.startup && !g.has_save => open(Panel::Quit)?,
            1 if g.ui.ask.is_some() => press(input, Dik::ESCAPE, t),
            2 if g.ui.ask.is_none() => open(Panel::Saves)?,
            3 if g.ui.windows.open(Win::Saves) && g.desk.slots.saves.is_empty() => {
                press(input, Dik::ESCAPE, t)
            }
            4 if !g.ui.windows.any() => open(Panel::Options)?,
            5 if g.ui.windows.open(Win::Settings) => press(input, Dik::ESCAPE, t),
            6 if !g.ui.windows.any() && g.startup => {
                let action = if self.story.enabled {
                    Action::Story
                } else {
                    Action::New
                };
                click_action(g, input, action, t)?;
            }
            7 if !g.startup => {
                if g.campaign.level != self.level
                    || g.campaign.exploding == self.book
                    || g.campaign.double_health != self.double_health
                {
                    return Err("New game ignored the chosen rules".into());
                }
                println!("Verified current title, cancel quit, load list, settings and new game.");
                self.welcome = WELCOME;
                self.probe = PROBES;
                return Ok(None);
            }
            n => {
                return Err(format!(
                    "Title step {n}, visible {:?}, question {}, {}",
                    g.shown_panel(),
                    g.ui.ask.is_some(),
                    g.note
                ));
            }
        }
        self.welcome += 1;
        Ok(Some(format!("current-title-{}", self.welcome)))
    }

    pub(super) fn welcome_step(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        self.redraw = true;
        let s = &g.settings;
        saver::flush();
        let dir = g.saves.as_ref().unwrap();
        let verify = |test: bool, name: &str| {
            if test {
                Ok(())
            } else {
                Err(format!(
                    "UI check {} failed. {name}  {:?} {:?}  {s:?}",
                    self.welcome, g.panel, g.hud.page
                ))
            }
        };
        let click = |input: &mut Input, a| click_action(g, input, a, t);
        let mut shot = "";
        match self.welcome {
            0 if t < 4 => return Ok(None),
            0 => {
                verify(
                    g.panel == Panel::Start && !g.has_save && !dir.join("autosave.json").exists(),
                    "fresh start",
                )?;
                away(g, input, t);
                shot = "start";
            }
            1 if g.panel == Panel::Start && self.shots.insert("quit-prompt".into()) => {
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            1 if g.panel == Panel::Quit => {
                verify(g.menu.selection == 0, "safe quit default")?;
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            1 if g.panel == Panel::Start && self.shots.insert("empty-list".into()) => {
                click(input, Action::Open(Panel::Saves))?;
                return Ok(None);
            }
            1 if g.panel == Panel::Saves => {
                verify(
                    g.hud.slots.iter().all(|slot| !slot.occupied),
                    "empty save list",
                )?;
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            1 if g.panel == Panel::Start => {
                click(input, Action::Open(Panel::Options))?;
                return Ok(None);
            }
            1 if g.panel == Panel::Options && self.shots.insert("open-sound".into()) => {
                click(input, Action::Open(Panel::Audio))?;
                return Ok(None);
            }
            1 if g.panel == Panel::Audio => {
                use menu::Edit::*;
                let music = Action::Audio(Slider(1));
                if self.shots.insert("start-drag".into()) {
                    drag(input, position(g, music)?, true, t);
                } else if self.shots.insert("end-drag".into()) {
                    verify(
                        s.audio.values[1] == 50 && g.menu.drag == Some(1),
                        "live music slider",
                    )?;
                    let (_, y) = position(g, music)?;
                    drag(input, (slider(g, 1, 63)?, y), false, t);
                } else if self.shots.insert("muted".into()) {
                    verify(
                        (61..=65).contains(&s.audio.values[1])
                            && s.audio == Settings::load(Some(dir)).audio,
                        "persist music volume",
                    )?;
                    click(input, Action::Audio(Mute))?;
                } else if self.shots.insert("unmute".into()) {
                    verify(s.audio.muted && s.audio.levels().master == 0, "mute")?;
                    press(input, Dik::SPACE, t);
                } else if self.shots.insert("voice-level".into()) {
                    verify(
                        !s.audio.muted && s.audio.values[1] < 70,
                        "unmute preserves balance",
                    )?;
                    press(input, Dik::DOWN, t);
                } else if self.shots.insert("lower".into()) {
                    press(input, Dik::LEFT, t);
                } else if self.shots.insert("audio".into()) {
                    verify(
                        s.audio.values[2] == 95 && s.audio == Settings::load(Some(dir)).audio,
                        "keyboard and saved volume",
                    )?;
                    if let Some(lock) = &g.menu.mixer {
                        verify(
                            s.audio.levels()
                                == lock.lock().unwrap_or_else(|e| e.into_inner()).levels(),
                            "actual live mix",
                        )?;
                    }
                    away(g, input, t);
                    return Ok(Some("audio".into()));
                } else if let Some(step) = self.volume_probe {
                    // Independent values reveal channels accidentally bound to
                    // each other, even when mute and the defaults work.
                    let levels = [25, 40, 55, 70, 85];
                    let row = step / 2;
                    if row < levels.len() {
                        let p = position(g, Action::Audio(Slider(row)))?;
                        if step % 2 == 0 {
                            drag(input, p, true, t);
                        } else {
                            verify(g.menu.drag == Some(row), "slider focus")?;
                            let x = slider(g, row, i32::from(levels[row]))?;
                            drag(input, (x, p.1), false, t);
                        }
                        self.volume_probe = Some(step + 1);
                    } else {
                        verify(
                            // On wide screens one step of the mouse is more than one percent.
                            (s.audio.values.iter().zip(levels)).all(|(v, l)| v.abs_diff(l) <= 1)
                                && g.menu.drag.is_none()
                                && s.audio == Settings::load(Some(dir)).audio,
                            "five independent saved levels",
                        )?;
                        if let Some(lock) = &g.menu.mixer {
                            verify(
                                s.audio.levels()
                                    == lock.lock().unwrap_or_else(|e| e.into_inner()).levels(),
                                "five mixer levels",
                            )?;
                        }
                        self.volume_probe = None;
                        println!(
                            "Verified all five audio sliders, focus release and persisted levels {levels:?}."
                        );
                        away(g, input, t);
                        return Ok(Some("five-levels".into()));
                    }
                } else if self.shots.insert("restore-sound".into()) {
                    click(input, Action::Audio(Reset))?;
                } else {
                    verify(
                        s.audio == menu::Audio::default()
                            && s.audio == Settings::load(Some(dir)).audio,
                        "restore sound",
                    )?;
                    println!(
                        "Verified empty saves, safe quit, slider drag, keyboard levels, mute, unmute and persisted sound reset."
                    );
                    press(input, Dik::ESCAPE, t);
                }
                return Ok(None);
            }
            1 => {
                verify(g.panel == Panel::Options, "sound back to settings")?;
                click(input, Action::Open(Panel::Display))?;
            }
            2 if self.window_test => click(input, Action::Screen(Mode::Windowed))?,
            3 if self.window_test => click(input, Action::WindowSize(0))?,
            4 if self.window_test => {
                verify(s.mode == Mode::Windowed && s.window == 0, "window preset")?;
                away(g, input, t);
                shot = "windowed";
            }
            5 if self.window_test => click(input, Action::Screen(Mode::Borderless))?,
            6 if self.window_test => {
                verify(s.mode == Mode::Borderless, "borderless menu")?;
                away(g, input, t);
                shot = "borderless";
            }
            7 if self.window_test => keypress(g, input, Bind::Fullscreen, t),
            8 if self.window_test => {
                verify(s.mode == Mode::Fullscreen, "fullscreen key")?;
                away(g, input, t);
                shot = "exclusive";
            }
            9 if self.window_test => keypress(g, input, Bind::Fullscreen, t),
            10 if self.window_test => {
                verify(s.mode == Mode::Windowed, "restore window")?;
                keypress(g, input, Bind::Borderless, t);
            }
            11 if self.window_test => {
                verify(s.mode == Mode::Borderless, "borderless key")?;
                click(input, Action::WindowSize(1))?;
            }
            12 if self.window_test => click(input, Action::Screen(self.start_mode))?,
            2 if self.quality_test => {
                verify(
                    g.display.hd_available
                        && g.display.hd_drawn
                        && s.hd_textures
                        && g.display.dlss_available
                        && g.display.dlss_drawn == 2
                        && s.dlss == 2,
                    "HD and DLSS Quality on a fresh profile",
                )?;
                click(input, Action::Adjust(Adjust::Hd(false)))?;
            }
            4 if self.quality_test => {
                verify(
                    !s.hd_textures && !g.display.hd_drawn && s == &Settings::load(Some(dir)),
                    "original textures",
                )?;
                click(input, Action::Adjust(Adjust::Hd(true)))?;
            }
            6..=12 if self.quality_test => {
                let i = self.welcome - 6;
                let steps = [2, 0, 1, 3, 4, 2, 2];
                verify(
                    g.display.hd_drawn
                        && s.hd_textures
                        && g.display.dlss_drawn == steps[i]
                        && s.dlss == steps[i]
                        && s == &Settings::load(Some(dir)),
                    "matching HD, DLSS and saved settings",
                )?;
                if i < 5 {
                    click(input, Action::Adjust(Adjust::Dlss(steps[i + 1])))?;
                } else if i == 6 {
                    println!(
                        "Verified live Original and HD textures, DLSS Off, DLAA, Balanced, Performance and Quality with saved settings."
                    );
                }
            }
            2 if self.ray_test => {
                verify(
                    g.display.rt_available && g.display.rt_drawn == 3 && s.ray_tracing == 3,
                    "High ray tracing active on a new profile",
                )?;
                click(input, Action::Adjust(Adjust::RayTracing(0)))?;
            }
            4 | 6 | 8 | 10 | 12 if self.ray_test => {
                let expected = [0, 1, 2, 4, 3];
                let i = (self.welcome - 4) / 2;
                verify(
                    s.ray_tracing == expected[i]
                        && g.display.rt_available
                        && g.display.rt_drawn == expected[i]
                        && s == &Settings::load(Some(dir)),
                    "matching hardware mode, display panel and persisted ray tracing",
                )?;
                if let Some(&next) = expected.get(i + 1) {
                    click(input, Action::Adjust(Adjust::RayTracing(next)))?;
                } else {
                    println!(
                        "Verified hardware ray tracing High on launch and live Off, Shadows, Lights, Ultra, High switches."
                    );
                }
            }
            // Keep the frame clock in sync with the hardware checks. A skipped
            // menu frame changes the animation poses in comparison captures.
            2..=12 => {}
            13 => {
                if self.window_test {
                    verify(
                        s.mode == self.start_mode && s == &Settings::load(Some(dir)),
                        "saved OS mode",
                    )?;
                    println!(
                        "Verified native window, desktop borderless, exclusive mode, both hotkeys and restored launch mode."
                    );
                }
                away(g, input, t);
                shot = "display";
            }
            14 => click(input, Action::Close)?,
            15 if s.double_health != self.double_health => {
                click(input, Action::ToggleHealth)?;
                return Ok(None);
            }
            15 if s.level != self.level => {
                click(input, Action::ToggleLevel)?;
                return Ok(None);
            }
            15 if s.exploding == self.book => {
                click(input, Action::ToggleTens)?;
                return Ok(None);
            }
            15 if (self.double_health || self.book) && self.shots.insert("rules".into()) => {
                verify(
                    s == &Settings::load(Some(dir)),
                    "persistent expedition defaults",
                )?;
                away(g, input, t);
                return Ok(Some("rules".into()));
            }
            15 if g.panel == Panel::Options => {
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            15 if self.story.enabled && self.story.alternate => {
                press(input, Dik::HOME, t);
                press(input, Dik::RETURN, t);
            }
            15 if self.story.enabled => click(input, Action::Story)?,
            15 => click(input, Action::New)?,
            16 => {
                verify(
                    !g.startup && g.panel == Panel::World && dir.join("autosave.json").exists(),
                    "first expedition",
                )?;
                let campaign = Campaign::read(&dir.join("autosave.json"))?;
                verify(
                    campaign.double_health == self.double_health
                        && campaign.exploding != self.book
                        && campaign.level == self.level,
                    "saved expedition rules",
                )?;
                println!(
                    "Verified new expedition with {} health and {}.",
                    campaign.health(),
                    if self.book {
                        "book specialties"
                    } else {
                        "exploding tens"
                    }
                );
                away(g, input, t);
                verify(
                    g.hud.places.len() == 19
                        && g.hud.pages == 1
                        && g.hud.cells().all(|(r, cell, _)| {
                            let x = g.layout().bar((r[0], r[1])).0;
                            match cell.tile {
                                bar::Tile::Gap | bar::Tile::Blood(_) => false,
                                bar::Tile::Use(i) => {
                                    x >= 761
                                        && cell.lane == bar::ITEMS
                                        && g.campaign.bag.count(i) > 0
                                }
                                bar::Tile::Skill(p) => {
                                    if x < 551 {
                                        cell.lane == bar::MOVES
                                    } else {
                                        x < 761 && cell.lane == bar::CUSTOM && bar::can_pin(p)
                                    }
                                }
                            }
                        }),
                    "moves / powers / owned items",
                )?;
                shot = "initial";
            }
            17 => click(input, Action::Adjust(Adjust::Rows(1)))?,
            18 => keypress(g, input, Bind::AddRow, t),
            19 => {
                verify(s.rows == 4 && g.hud.places.len() == 29, "four rows")?;
                away(g, input, t);
                shot = "four-rows";
            }
            20 => click(input, Action::Adjust(Adjust::Lock))?,
            21 => drag(input, position(g, Action::Divider(0))?, true, t),
            22 => {
                let (x, y) = position(g, Action::Divider(0))?;
                drag(input, (x + 20, y), false, t);
            }
            23 => {
                verify(s.cuts == [6, 10], "left divider")?;
                drag(input, position(g, Action::Divider(1))?, true, t);
            }
            24 => {
                let (x, y) = position(g, Action::Divider(1))?;
                drag(input, (x + 20, y), false, t);
            }
            25 => {
                verify(s.cuts == [6, 11], "right divider")?;
                drag(input, position(g, Action::Select(Attack::Strike))?, true, t);
            }
            26 => drag(input, position(g, Action::Select(Attack::Great))?, false, t),
            27 => {
                verify(
                    s.slots[0].starts_with(&[
                        bar::Tile::Skill(Plan::Single(Attack::Great)),
                        bar::Tile::Skill(Plan::Single(Attack::Head)),
                        bar::Tile::Skill(Plan::Single(Attack::Strike)),
                    ]) && g.armed.is_none(),
                    "reorder without casting",
                )?;
                input.inject(
                    Injection::Key {
                        dik: Dik::LSHIFT,
                        down: true,
                    },
                    t,
                );
                click(input, Action::Plan(Plan::Run))?;
                input.inject(
                    Injection::Key {
                        dik: Dik::LSHIFT,
                        down: false,
                    },
                    t,
                );
            }
            28 => {
                verify(
                    !g.sprint
                        && s.favourites().len() == 6
                        && s.favourites().contains(&bar::Tile::Skill(Plan::Run))
                        && s == &Settings::load(Some(dir)),
                    "pin command",
                )?;
                away(g, input, t);
                shot = "layout";
            }
            29 => click(input, Action::Tab(5))?,
            30 => {
                verify(s.tab == 5 && g.hud.places.len() == 6, "custom favourites")?;
                keypress(g, input, Bind::Lock, t);
            }
            31 => click(input, Action::Tab(1))?,
            32 => {
                for bind in [Bind::LessRow, Bind::LessRow, Bind::Bigger] {
                    keypress(g, input, bind, t);
                }
            }
            33 => keypress(g, input, Bind::Bigger, t),
            34 => {
                verify(
                    s.scale == 2 && s.locked && g.hud.pages == 2 && g.hud.places.len() == 20,
                    "large icons",
                )?;
                away(g, input, t);
                shot = "large";
            }
            35 => {
                let (x, y) = slot(g);
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(Injection::Wheel { notches: -1 }, t);
            }
            36 => {
                verify(g.hud.page == 1 && g.hud.places.len() == 6, "second page")?;
                click(input, Action::Adjust(Adjust::Page(-1)))?;
            }
            37 => {
                verify(g.hud.page == 0, "page arrow")?;
                click(input, Action::Tab(2))?;
            }
            38 => {
                verify(s.tab == 2 && g.hud.places.len() == 14, "expanded powers")?;
                away(g, input, t);
                shot = "powers";
            }
            39 => {
                for _ in 0..2 {
                    keypress(g, input, Bind::CycleBar, t);
                }
            }
            40 => {
                verify(
                    s.tab == 3
                        && g.hud.places.len() == 4
                        && g.hud.cells().all(|(_, c, _)| c.lane == bar::ITEMS),
                    "cycle to items",
                )?;
                click(input, Action::Tab(4))?;
            }
            41 => {
                verify(s.tab == 4 && g.hud.places.len() == 12, "reactions tab")?;
                for _ in 0..2 {
                    keypress(g, input, Bind::AddRow, t);
                }
                click(input, Action::Tab(4))?;
            }
            42 => {
                verify(s.tab == 0, "return to combined")?;
                click(input, Action::ToggleLog)?;
            }
            43 | 44 => {}
            45 => {
                let (x, y) = on_small_map(g)?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(Injection::Wheel { notches: 1 }, t);
            }
            46 => {
                verify(
                    s.zoom == 2 && s == &Settings::load(Some(dir)),
                    "settings persist",
                )?;
                away(g, input, t);
                shot = "resized";
            }
            47 => keypress(g, input, Bind::LessRow, t),
            48 => keypress(g, input, Bind::Smaller, t),
            49 => {
                verify(s.rows == 3 && s.scale == 1, "reduce size")?;
                click(input, Action::Adjust(Adjust::Scale(1)))?;
            }
            50 => {
                verify(s.scale == 2, "scale button")?;
                click(input, Action::Adjust(Adjust::Scale(-2)))?;
            }
            51 => {
                verify(s.scale == 0, "cycle size")?;
                wheel(g, input, Dik::LCONTROL, 1, t);
            }
            52 => {
                verify(s.scale == 1, "control wheel")?;
                wheel(g, input, Dik::LSHIFT, -1, t);
            }
            53 => {
                verify(s.rows == 2, "shift wheel")?;
                click(input, Action::Adjust(Adjust::Objective))?;
            }
            54 => {
                verify(!s.objective, "collapse objective")?;
                click(input, Action::Adjust(Adjust::Objective))?;
            }
            55 => {
                verify(s.objective, "expand objective")?;
                press(input, Dik::ESCAPE, t);
            }
            56 if g.panel == Panel::Menu && self.shots.insert("pause".into()) => {
                away(g, input, t);
                return Ok(Some("pause".into()));
            }
            56 if g.panel == Panel::Menu => {
                click(input, Action::Open(Panel::Options))?;
                return Ok(None);
            }
            56 => click(input, Action::Open(Panel::Display))?,
            57 => click(input, Action::Adjust(Adjust::Reset))?,
            58 => {
                verify(
                    s == &Settings {
                        mode: s.mode,
                        // --original-test starts without them.
                        hd_textures: s.hd_textures,
                        // The rules chosen for the story are not layout.
                        double_health: g.campaign.double_health,
                        exploding: g.campaign.exploding,
                        level: g.campaign.level,
                        ..Default::default()
                    },
                    "reset layout",
                )?;
                press(input, Dik::ESCAPE, t);
            }
            59 if g.panel == Panel::Options => {
                press(input, Dik::ESCAPE, t);
                return Ok(None);
            }
            59 => {
                verify(g.panel == Panel::Menu, "back to pause")?;
                press(input, Dik::ESCAPE, t);
            }
            60 => click(input, Action::Open(Panel::Customize(0, None)))?,
            61 => {
                verify(g.panel == Panel::Customize(0, None), "middle picker")?;
                click(input, Action::Open(Panel::Customize(1, None)))?;
            }
            62 => {
                away(g, input, t);
                shot = "picker";
            }
            63 => click(input, Action::Favorite(Plan::Feint))?,
            64 => {
                verify(
                    s.favourites().len() == 6
                        && s.favourites().contains(&bar::Tile::Skill(Plan::Feint))
                        && s == &Settings::load(Some(dir)),
                    "add power without executing",
                )?;
                click(input, Action::Close)?;
            }
            65 => {
                verify(
                    g.panel == Panel::World && g.hud.places.len() == 20 && g.armed.is_none(),
                    "return after picking",
                )?;
                keypress(g, input, Bind::Lock, t);
            }
            66 => {
                let (x, y) = position(g, Action::Plan(Plan::Feint))?;
                input.inject(Injection::MouseMove { x, y }, t);
                for down in [true, false] {
                    input.inject(
                        Injection::MouseButton {
                            button: MouseButton::Right,
                            down,
                        },
                        t,
                    );
                }
            }
            67 => {
                verify(s.favourites().len() == 5, "remove a pin")?;
                drag(input, position(g, Action::Plan(Plan::Run))?, true, t);
            }
            68 => drag(
                input,
                position(g, Action::Open(Panel::Customize(0, Some(5))))?,
                false,
                t,
            ),
            69 => {
                verify(
                    s.favourites().len() == 6
                        && g.hud
                            .cells()
                            .filter(|(_, c, _)| c.tile == bar::Tile::Skill(Plan::Run))
                            .count()
                            == 1
                        && !g.sprint,
                    "drag left to middle without duplicates",
                )?;
                drag(input, position(g, Action::Plan(Plan::Run))?, true, t);
            }
            70 => drag(input, position(g, Action::Select(Attack::Great))?, false, t),
            71 => {
                verify(s.favourites().len() == 5 && !g.sprint, "return to moves")?;
                drag(input, position(g, Action::Plan(Plan::Aim))?, true, t);
            }
            72 => {
                // The tenth slot of the middle part, which holds nothing yet.
                let empty = Action::Open(Panel::Customize(0, Some(9)));
                drag(input, position(g, empty)?, false, t);
            }
            73 => {
                verify(
                    s.favourites().get(9) == Some(&bar::Tile::Skill(Plan::Aim))
                        && s.favourites()[2] == bar::Tile::Gap
                        && s == &Settings::load(Some(dir)),
                    "drag into an empty middle slot and preserve the gap",
                )?;
                drag(input, position(g, Action::Plan(Plan::Aim))?, true, t);
            }
            74 => drag(
                input,
                position(g, Action::Open(Panel::Customize(0, Some(2))))?,
                false,
                t,
            ),
            75 => {
                verify(
                    s.favourites() == Settings::default().favourites() && g.aim.is_none(),
                    "restore original power layout",
                )?;
                keypress(g, input, Bind::Lock, t);
            }
            76 => keypress(g, input, Bind::Skills, t),
            77 => click(input, Action::Favorite(Plan::Single(Attack::Limb)))?,
            78 => {
                verify(
                    s.favourites()
                        .contains(&bar::Tile::Skill(Plan::Single(Attack::Limb)))
                        && g.panel == Panel::Maneuvers(0)
                        && g.armed.is_none(),
                    "pin from K without attacking",
                )?;
                click(input, Action::Favorite(Plan::Single(Attack::Limb)))?;
            }
            79 => press(input, Dik::ESCAPE, t),
            80 => click(input, Action::Item(Item::Torch))?,
            81 => {
                verify(
                    g.campaign.bag.lit && !g.hero().acted,
                    "light torch from right bar",
                )?;
                click(input, Action::Item(Item::Torch))?;
            }
            82 => keypress(g, input, Bind::Camp, t),
            83 => click(input, Action::Stash(Item::Minor, 2))?,
            84 => press(input, Dik::ESCAPE, t),
            85 => {
                verify(
                    !g.campaign.bag.lit
                        && g.campaign.bag.count(Item::Minor) == 0
                        && g.hud.places.len() == 18
                        && g.hud
                            .cells()
                            .all(|(_, c, _)| c.tile != bar::Tile::Use(Item::Minor)),
                    "last elixir removed from tray",
                )?;
                keypress(g, input, Bind::Camp, t);
            }
            86 => click(input, Action::Retrieve(Item::Minor, 2))?,
            87 => press(input, Dik::ESCAPE, t),
            88 => {
                verify(
                    g.hud.places.len() == 19
                        && g.hud.cells().any(|(_, c, _)| {
                            c.lane == bar::ITEMS && c.tile == bar::Tile::Use(Item::Minor)
                        }),
                    "elixir returned to item section",
                )?;
                click(input, Action::Plan(Plan::Swap))?;
            }
            89 => {
                verify(g.campaign.bag.ranged, "ready bow from weapon switch")?;
                click(input, Action::Plan(Plan::Swap))?;
            }
            90 => {
                verify(
                    !g.campaign.bag.ranged && s.favourites() == Settings::default().favourites(),
                    "restore melee set",
                )?;
                keypress(g, input, Bind::Lock, t);
            }
            91 => click(input, Action::Open(Panel::Customize(0, Some(8))))?,
            92 => {
                verify(
                    g.panel == Panel::Customize(0, Some(8)),
                    "select empty square",
                )?;
                click(input, Action::Open(Panel::Customize(1, Some(8))))?;
            }
            93 => {
                away(g, input, t);
                shot = "pick-square";
            }
            94 => click(input, Action::Favorite(Plan::Feint))?,
            95 => {
                verify(
                    g.panel == Panel::World
                        && s.favourites().get(8) == Some(&bar::Tile::Skill(Plan::Feint))
                        && s.favourites()[5..8].iter().all(|t| *t == bar::Tile::Gap)
                        && s == &Settings::load(Some(dir))
                        && !g.hero().acted,
                    "place in the requested square, skipping other free squares",
                )?;
                away(g, input, t);
                shot = "placed";
            }
            96 => click(input, Action::Open(Panel::Customize(0, Some(7))))?,
            97 => click(input, Action::Favorite(Plan::Feint))?,
            98 => {
                verify(
                    g.panel == Panel::World
                        && s.favourites().len() == 8
                        && s.favourites()[7] == bar::Tile::Skill(Plan::Feint)
                        && s == &Settings::load(Some(dir)),
                    "move existing power by choosing it again",
                )?;
                click(input, Action::Open(Panel::Customize(0, Some(9))))?;
            }
            99 => click(input, Action::Close)?,
            100 => {
                verify(
                    g.panel == Panel::World && s.favourites().len() == 8,
                    "cancel square selection",
                )?;
                keypress(g, input, Bind::Lock, t);
            }
            101 => click(input, Action::Open(Panel::Customize(0, None)))?,
            102 => click(input, Action::Favorite(Plan::Feint))?,
            103 => click(input, Action::Close)?,
            104 => {
                verify(
                    s.favourites() == Settings::default().favourites()
                        && s.locked
                        && g.panel == Panel::World
                        && !g.hero().acted,
                    "restore after choosing slots",
                )?;
                if self.routed && self.expanded {
                    for bind in [Bind::AddRow, Bind::AddRow, Bind::Bigger, Bind::Bigger] {
                        keypress(g, input, bind, t);
                    }
                }
                println!(
                    "Verified New Expedition, display panel, 2/3/4 rows, six tabs, paging, lock, drag, pins, slot selection, middle picker, usable items, resizing, minimap zoom and settings."
                );
            }
            _ => unreachable!(),
        }
        self.welcome += 1;
        if !shot.is_empty() {
            self.shots.insert(shot.into());
        }
        Ok((!shot.is_empty()).then(|| shot.into()))
    }
}
