//! An optional combination sits just above the normal tray. The normal
//! attack path never visits the draft, even when choosing an armour gap.
use super::*;

impl Gate {
    pub(in crate::gate) fn plan_button(&self, c: &mut Canvas, r: Box2) {
        c.button(r, "Combine", Action::Open(Panel::Planner), false);
        c.tooltip(
            r,
            "Combine actions",
            vec![
                "Optional. Use several moves in the same round.".into(),
                "Preview penalties, change targets or pin a combination.".into(),
            ],
        );
    }

    fn draft_card(&self, c: &mut Canvas, i: usize) {
        let s = self.draft.series;
        let step = self.draft.palette(i, &self.campaign.bag);
        let x = 110 + 170 * (i as i32 % 3);
        let y = 465 + 42 * (i as i32 / 3) + if i >= 6 { 32 } else { 0 };
        let r = [x, y, 166, 39];
        let cmd = Action::Compose(Edit::Add(step));
        let hot = c.zone(r, cmd);
        let focus = self.draft.focus == Some(i);
        let preview = s
            .appended(step)
            .ok_or("Slots full")
            .and_then(|next| self.series_preview(next))
            .and_then(|costs| costs.last().copied().ok_or("Choose a move."));
        let ink = if preview.is_ok() || hot { IVORY } else { DIM };
        c.rect(r, if hot || focus { 0xff481622 } else { 0xff1d1b25 });
        c.border(
            r,
            if hot || focus {
                IVORY
            } else if preview.is_ok() {
                RIM
            } else {
                EDGE
            },
        );
        c.icon(
            step.icon(),
            [x + 4, y + 3, 32, 32],
            if preview.is_ok() { 1.2 } else { 0.65 },
        );
        let summary = preview.ok().map(roll_text);
        c.txt(
            x + 40,
            y + if summary.is_some() { 17 } else { 24 },
            &c.fit(step.label(), BODY, 122),
            ink,
            BODY,
        );
        if let Some(summary) = summary {
            c.txt(x + 40, y + 31, &c.fit(&summary, SMALL, 122), DIM, SMALL);
        }
        if hot {
            c.tooltip(r, step.label(), self.planner_hint(cmd, false));
        }
    }

    fn draft_row(&self, c: &mut Canvas, i: usize, cost: Option<(u8, u8)>) {
        let s = self.draft.series;
        let x = 635;
        let y = 465 + i as i32 * 46;
        let r = [x, y, 534, 42];
        let Some(step) = s.0[i] else {
            c.border(r, EDGE);
            c.txt(x + 12, y + 26, &(i + 1).to_string(), DIM, BODY);
            if i == s.count() {
                let prompt = if self.phase == Phase::React && i == 0 {
                    "Choose a defense first"
                } else if i == 0 {
                    "Choose a move on the left"
                } else {
                    "Add a move or use this combination"
                };
                c.center(x + 267, y + 26, prompt, DIM, BODY);
            }
            return;
        };
        let cmd = Action::Compose(Edit::Inspect(i));
        let hot = c.zone([x, y, 428, 42], cmd);
        c.rect(r, if hot { 0xff411a25 } else { 0xff1d1b25 });
        c.border(r, if hot { IVORY } else { RIM });
        c.txt(x + 12, y + 26, &(i + 1).to_string(), SILVER, BODY);
        c.icon(step.icon(), [x + 32, y + 4, 33, 33], 1.2);
        let target = match step {
            Step::Attack(_, Some(j)) => format!(
                "{}   {}    /    {:.1} m",
                self.units[j].score,
                self.units[j].name(),
                self.range(j) / METRE
            ),
            Step::Attack(_, None) => "Current target".into(),
            Step::Guard(_) if self.phase == Phase::React && i == 0 => "Against this attack".into(),
            Step::Guard(_) => "When attacked".into(),
            _ => "At initiative".into(),
        };
        c.txt(x + 72, y + 18, &c.fit(step.label(), BODY, 201), IVORY, BODY);
        c.txt(x + 72, y + 33, &c.fit(&target, SMALL, 201), DIM, SMALL);
        let modifier = if s.full_defense() {
            if i == 0 {
                "Full pool".into()
            } else {
                format!("-{i} prior")
            }
        } else if s.count() == 1 {
            "Single action".into()
        } else {
            format!("-{}d  /  +{} difficulty", i + 1, i + 1)
        };
        c.right(
            x + 410,
            y + 18,
            &cost.map_or_else(|| "Check order".into(), roll_text),
            if cost.is_some() { SILVER } else { RED },
            BODY,
        );
        c.right(x + 410, y + 33, &modifier, DIM, SMALL);
        if hot {
            c.tooltip(r, step.label(), self.planner_hint(cmd, false));
        }
        for (j, text, edit, ok, hint) in [
            (0, "<", Edit::Swap(i, i.saturating_sub(1)), i > 0, "Earlier"),
            (1, ">", Edit::Swap(i, i + 1), i + 1 < s.count(), "Later"),
            (2, "x", Edit::Remove(i), true, "Remove"),
        ] {
            if ok {
                let b = [x + 430 + j * 34, y + 6, 30, 30];
                c.button(b, text, Action::Compose(edit), false);
                c.tooltip(b, hint, vec![step.label().into()]);
            }
        }
    }

    pub(in crate::gate) fn planner(&self, c: &mut Canvas) {
        let dock = [95, 420, 1090, 292];
        c.zone(dock, Action::Block);
        c.panel(dock);
        c.txt(112, 448, "Combine", SILVER, TITLE);
        let prompt = if self.phase == Phase::React {
            self.response_title()
        } else if self.phase == Phase::Explore {
            "Save a combination to use in combat".into()
        } else {
            "Add up to four moves in order".into()
        };
        c.txt(
            222,
            447,
            &c.fit(&prompt, BODY, 395),
            if self.phase == Phase::React {
                RED
            } else {
                IVORY
            },
            BODY,
        );
        let target = self.draft.target.map_or_else(
            || "Current target on use".into(),
            |j| {
                format!(
                    "{}   {}   /   {:.1} m",
                    self.units[j].score,
                    self.units[j].name(),
                    self.range(j) / METRE
                )
            },
        );
        c.txt(637, 446, "Next target", DIM, BODY);
        c.center(928, 446, &c.fit(&target, BODY, 279), IVORY, BODY);
        if self.draft_targets().len() > 1 {
            for (x, d, text) in [(748, -1, "<"), (1076, 1, ">")] {
                c.button(
                    [x, 429, 33, 27],
                    text,
                    Action::Compose(Edit::Target(d)),
                    false,
                );
            }
        }
        c.button([1121, 429, 47, 27], "Esc", Action::Close, false);
        c.line((110, 460), (1169, 460), RIM);
        for i in 0..6 + self.draft.attacks().len() {
            self.draft_card(c, i);
        }
        for (j, name) in ["Weapon", "Brawl", "Ranged"].into_iter().enumerate() {
            c.button(
                [110 + 170 * j as i32, 549, 166, 28],
                name,
                Action::Compose(Edit::Page(j as u8)),
                self.draft.page == j as u8,
            );
        }
        let s = self.draft.series;
        let preview = self.series_preview(s);
        for i in 0..4 {
            self.draft_row(c, i, preview.as_ref().ok().and_then(|v| v.get(i)).copied());
        }
        let valid = self.draft_valid();
        let (msg, ink) = if !self.hud.bar_message.is_empty() {
            (
                self.hud.bar_message.as_str(),
                if valid.err() == Some(self.hud.bar_message.as_str()) {
                    RED
                } else {
                    SILVER
                },
            )
        } else if s.count() == 0 {
            ("Choose a move. Previewing it spends nothing.", IVORY)
        } else if let Err(why) = valid {
            (
                why,
                if self.phase == Phase::Explore {
                    DIM
                } else {
                    RED
                },
            )
        } else {
            (self.sequence_summary(s), IVORY)
        };
        c.txt(112, 681, &c.fit(msg, BODY, 509), ink, BODY);
        let guide = if self.draft.focus.is_some() {
            "Arrows + Space    /    PgUp or PgDn    /    Backspace to undo"
        } else {
            "Click a step to change its target. Press a slot key to save."
        };
        c.txt(112, 697, guide, DIM, SMALL);
        let shortcut = self.draft.shortcut();
        let pin = if self.draft.slot().is_some() {
            "Place in slot"
        } else if shortcut
            .is_some_and(|p| self.settings.favourites().contains(&bar::Tile::Skill(p)))
        {
            "Unpin"
        } else {
            "Pin to bar"
        };
        let label = format!("Use now   {}", self.keys.hint(Bind::Proceed));
        for (r, name, edit, enabled) in [
            ([635, 665, 98, 35], "Clear", Edit::Reset, s.count() > 0),
            ([739, 665, 157, 35], pin, Edit::Pin, shortcut.is_some()),
            (
                [902, 665, 267, 35],
                label.as_str(),
                Edit::Declare,
                valid.is_ok(),
            ),
        ] {
            let cmd = Action::Compose(edit);
            if enabled {
                c.button(r, &c.fit(name, BODY, r[2] - 16), cmd, edit == Edit::Declare);
            } else {
                c.zone(r, cmd);
                c.rect(r, 0xff14131b);
                c.border(r, EDGE);
                c.center(r[0] + r[2] / 2, r[1] + 23, name, DIM, BODY);
            }
            if inside(r, c.cursor) && edit != Edit::Reset {
                c.tooltip(r, name, self.planner_hint(cmd, false));
            }
        }
    }
}
