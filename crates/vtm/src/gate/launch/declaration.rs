//! Exercise the real key, hit-test and hover paths without touching player saves.
use super::*;
use planner::Edit;

impl Check {
    pub(super) fn check_plan(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
        movie: bool,
    ) -> Result<Option<String>, String> {
        let guard = Step::Guard(Defense::Parry(0));
        let dodge = Step::Guard(Defense::Dodge(0));
        let target = g.plan_target().ok_or("Missing declaration target")?;
        let strike = Step::Attack(Attack::Strike, Some(target));
        let expected = Series([Some(guard), Some(strike), None, None]);
        let layout = g.draft.steps();
        let saved = Plan::Series(expected.template());
        let pinned = g.settings.favourites().contains(&bar::Tile::Skill(saved));
        let key = Bind::Slot10;
        let mut shot = None;
        let click_edit = |input: &mut Input, edit| click_action(g, input, Action::Compose(edit), t);
        let away = |input: &mut Input| park(g, input, (54, 58), t);
        self.redraw = true;
        if let Some(bytes) = &self.undisturbed
            && g.turn_snapshot()? != *bytes
        {
            return Err(format!(
                "Editing a plan spent a resource or advanced the turn at step {}.",
                self.compose
            ));
        }
        match self.compose {
            0 => {
                self.undisturbed = Some(g.turn_snapshot()?);
                keypress(g, input, Bind::Reactions, t);
            }
            1 if g.panel == Panel::Maneuvers(1) => {
                click_action(g, input, Action::Open(Panel::Planner), t)?;
            }
            2 if g.panel == Panel::Planner => press(input, Dik::ESCAPE, t),
            3 if g.panel == Panel::Maneuvers(1) => press(input, Dik::ESCAPE, t),
            4 if g.panel == Panel::World => keypress(g, input, Bind::PlanRound, t),
            5 if g.panel == Panel::Planner => click_edit(input, Edit::Page(0))?,
            6 => press(input, Dik::SPACE, t),
            7 if layout.0[0] == Some(guard) => press(input, Dik::DOWN, t),
            8 => press(input, Dik::DOWN, t),
            9 => press(input, Dik::SPACE, t),
            10 if g.panel
                == Panel::Targeting(target, Attack::Strike, targeting::Origin::Planner) =>
            {
                keypress(g, input, Bind::Proceed, t);
            }
            11 if layout == expected => click_edit(input, Edit::Add(dodge))?,
            12 if layout.0[2] == Some(dodge) => click_edit(input, Edit::Swap(2, 1))?,
            13 if layout.0[1] == Some(dodge) => {
                click_edit(input, Edit::Add(Step::Attack(Attack::Sweep, Some(target))))?
            }
            14 if layout.0[3].is_some() && g.series_preview(layout).is_err() => {
                click_edit(input, Edit::Declare)?;
            }
            15 if g.panel == Panel::Planner && !g.hud.bar_message.is_empty() => {
                away(input);
                shot = Some("invalid-plan".to_owned());
            }
            16 => press(input, Dik::BACK, t),
            17 if layout.0[3].is_none() => click_edit(input, Edit::Remove(1))?,
            18 if layout == expected => click_edit(input, Edit::Pin)?,
            19 if pinned => click_edit(input, Edit::Pin)?,
            20 if !pinned && g.keys.override_plan(key).is_none() => keypress(g, input, key, t),
            21 if g.keys.override_plan(key) == Some(saved) => keypress(g, input, key, t),
            22 if g.keys.override_plan(key).is_none() => {
                let (x, y) = position(g, Action::Compose(Edit::Inspect(1)))?;
                input.inject(Injection::MouseMove { x, y }, t);
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: true,
                    },
                    t,
                );
            }
            23 if g.hud.last_tip.as_ref().is_some_and(|(a, tip)| {
                *a == Action::Compose(Edit::Inspect(1)) && tip.lines.len() >= 3
            }) =>
            {
                keypress(g, input, Bind::Examine, t);
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: false,
                    },
                    t,
                );
            }
            24 if g.hud.pinned.is_some() => {
                away(input);
                shot = Some("declared-dice".to_owned());
            }
            25 => keypress(g, input, Bind::Examine, t),
            26 if g.hud.pinned.is_none() => {
                click_edit(input, Edit::Page(0))?;
                shot = Some("planner".to_owned());
                if movie {
                    self.delay = 32;
                }
            }
            27 if layout == expected && g.series_preview(layout).is_ok() => {
                self.undisturbed = None;
                self.paired = true;
                keypress(g, input, Bind::Proceed, t);
                println!(
                    "Verified a four-step edit, invalid order, clear, target-free pin, slot toggle, Alt details and a Parry + Strike declaration."
                );
            }
            n => {
                return Err(format!(
                    "Planner check {n} failed in {:?}, {layout:?}. {} {}",
                    g.panel, g.note, g.hud.bar_message
                ));
            }
        }
        self.compose += 1;
        Ok(shot)
    }
}
