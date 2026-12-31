use super::*;
use vitae::Power::{Feed, Mend, Strength};
use vtm_game::rpg::dark_ages::Damage;

impl JourneyAudit {
    pub(super) fn embrace(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        before: &Campaign,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let f = g.hero().f;
        let lethal = f.soak(Damage::Lethal, 0, true);
        if !before.journey.watch.locket
            || before.vitae().is_some()
            || c.xp() != before.xp()
            || c.journey.oath != before.journey.oath
            || c.floors != before.floors
            || c.training != before.training
            || c.bag != before.bag
            || c.willpower != before.willpower
        {
            return Err("Embrace lost the mortal history".into());
        }
        let saved = || Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"));
        // Christof walks to the ambush by himself, so the mortal save is read under the film.
        if c.journey.room == Room::LastWalk && !self.gate {
            if f.vampire || lethal != 0 || c.vitae().is_some() {
                return Err("Early blood".into());
            }
            if g.reload.is_none() {
                self.gate = true;
                g.reload = Some(saved()?);
                return Ok(self.frame("mortal"));
            }
            return Ok(None);
        }
        if g.cinematic() {
            if self.detour > 0 {
                return Err("Reload replayed the Embrace".into());
            }
            if g.story.talk.is_some()
                && let Some(s) = self.frame("awakening")
            {
                return Ok(Some(s));
            }
            return self.lines(g, input, t);
        }
        if !g.ready() {
            return Ok(None);
        }
        if matches!(c.journey.room, Room::Assault | Room::LastWalk) {
            if f.vampire || lethal != 0 || c.vitae().is_some() || g.usable(Action::Blood(Mend)) {
                return Err("Early blood".into());
            }
            keypress(g, input, Bind::Route, t);
            self.routes += 1;
            return Ok(None);
        }
        let v = c.vitae().ok_or("Still mortal")?;
        if !self.gate
            || !f.vampire
            || !v.instructed
            || v.generation != 9
            || lethal != f.stamina
            || lethal == 0
            || g.best_heal().is_some()
            || !self.snapshots.contains("film")
            || !self.snapshots.contains("awakening")
        {
            return Err(format!(
                "Bad awakening {v:?} / {lethal} / {:?}",
                self.snapshots
            ));
        }
        let step = self.detour;
        if g.new_screen() && (1..=5).contains(&step) && g.settings.tab != bar::POWERS {
            click_spot(g, input, "Button(Other(713))", t)?;
            return Ok(None);
        }
        let healing = before.wounds > 0;
        match step {
            0 | 1 => {
                if v.pool != 5
                    || v.spent != 0
                    || f.wounds != before.wounds
                    || v.accepted
                    || v.strength != 0
                    || g.usable(Action::Blood(Mend)) != healing
                {
                    return Err("Bad first blood".into());
                }
                if step == 0 {
                    g.reload = Some(saved()?)
                } else {
                    click_action(
                        g,
                        input,
                        Action::Blood(if healing { Mend } else { Strength }),
                        t,
                    )?;
                }
            }
            2 => {
                if v.pool != 4
                    || v.spent != 1
                    || f.wounds != before.wounds.saturating_sub(f.boxes(1))
                {
                    return Err(format!("Healing {} / {} / {:?}", f.wounds, g.note, v));
                }
                click_action(g, input, Action::Blood(Strength), t)?;
            }
            3 | 4 => {
                if v.pool != 3
                    || v.spent != 2
                    || v.strength != if healing { 1 } else { 2 }
                    || g.usable(Action::Blood(Strength))
                {
                    return Err(format!("Spend limit {} / {:?}", g.note, v));
                }
                if step == 3 {
                    click_action(g, input, Action::Blood(Strength), t)?
                } else {
                    g.reload = Some(saved()?)
                }
            }
            5 => {
                if v.pool != 3
                    || v.spent != 2
                    || v.allowance() != 0
                    || !g.usable(Action::Blood(Feed))
                {
                    return Err(format!("Save refreshed blood {v:?}"));
                }
                if !self.alternate {
                    click_action(g, input, Action::Blood(Feed), t)?
                }
            }
            _ => {
                if v.accepted == self.alternate
                    || v.pool != if self.alternate { 3 } else { 4 }
                    || g.usable(Action::Blood(Feed)) != self.alternate
                {
                    return Err(format!("Bad draught {v:?} / {}", g.note));
                }
                if step == 6 {
                    g.reload = Some(saved()?);
                    self.detour = 7;
                    return Ok(None);
                }
                if !self.alternate
                    && g.sites.iter().any(|s| {
                        s.kind == SiteKind::Prague(prague::Visit::Sire)
                            && distance(s.at, g.hero().at) < 64.
                    })
                {
                    return Err("Overlapping the sire".into());
                }
                if let Some(s) = self.frame("blood") {
                    return Ok(Some(s));
                }
                println!(
                    "Phase 31 verified. Mortal and Brujah reloads, {} voiced advances, {} XP. Lethal soak 0 -> {lethal}, pool {}/14, offered draught {}, denied overspend.",
                    self.spoken,
                    c.xp(),
                    v.pool,
                    v.accepted
                );
                self.finished = true;
            }
        }
        self.detour += 1;
        Ok(None)
    }
}
