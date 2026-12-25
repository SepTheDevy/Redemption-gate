//! Both views read the same chronological slice. Only a hovered entry is
//! cloned, so a pinned roll is still the roll the player actually inspected.
use super::*;
use crate::gate::canvas::*;

mod card;
const COLUMNS: [(Stage, &str, i32); 4] = [
    (Stage::Attack, "Attack", 594),
    (Stage::Defense, "Defense", 701),
    (Stage::Damage, "Damage", 808),
    (Stage::Soak, "Soak", 915),
];

/// Row `j` of the log page, inside its window.
fn page_row(j: usize) -> Box2 {
    [108, 171 + j as i32 * 40, 1062, 40]
}
/// Where row `j` shows one stage of a roll, or its names without a stage.
pub(in crate::gate) fn page_spot(j: usize, stage: Option<Stage>) -> Point {
    let [x, y, _, h] = page_row(j);
    let column = COLUMNS.iter().find(|c| Some(c.0) == stage);
    (column.map_or(x + 106, |c| c.2), y + h / 2)
}

pub(super) fn window(len: usize, count: usize, older: usize) -> std::ops::Range<usize> {
    let end = len - older.min(len.saturating_sub(count));
    end.saturating_sub(count)..end
}

impl Tone {
    fn color(self) -> u32 {
        match self {
            Tone::Round | Tone::Reward => AMBER,
            Tone::Incoming | Tone::Danger => RED,
            Tone::Outgoing => MINT,
            Tone::Guard => 0xffaecdf6,
            Tone::Miss => DIM,
            Tone::Note => SILVER,
        }
    }
}

impl Check {
    pub(in crate::gate::combat_log) fn total(&self) -> u8 {
        self.roll.successes.saturating_add(self.automatic)
    }

    fn count(&self) -> String {
        if self.roll.botch {
            "Botch".into()
        } else if self.roll.dice.is_empty() && self.difficulty == 0 && self.label == "Fire" {
            "1 fire".into()
        } else {
            self.total().to_string()
        }
    }

    fn ink(&self) -> u32 {
        if self.roll.botch {
            RED
        } else if self.total() == 0 {
            DIM
        } else {
            match self.stage {
                Stage::Defense | Stage::Soak => 0xffaecdf6,
                Stage::Attack => MINT,
                Stage::Damage => AMBER,
            }
        }
    }
}

impl Entry {
    fn names(&self, c: &mut Canvas, x: i32, base: i32, width: i32) {
        if self.actor.is_empty() {
            let color = if self.tone == Tone::Round {
                AMBER
            } else {
                IVORY
            };
            c.txt(x, base, &c.fit(&self.action, BODY, width), color, BODY);
            return;
        }
        let color = if self.friendly { MINT } else { IVORY };
        if self.target.is_empty() {
            let name = format!("{}   {}", self.actor, self.action);
            c.txt(x, base, &c.fit(&name, BODY, width), color, BODY);
            return;
        }
        let left = c.width(BODY, &self.actor);
        let right = c.width(BODY, &self.target);
        let space = width - 24;
        let actor = c.fit(
            &self.actor,
            BODY,
            (space - right).max((space / 2).min(left)),
        );
        c.txt(x, base, &actor, color, BODY);
        let a = x + c.width(BODY, &actor) + 6;
        c.line((a, base - 5), (a + 11, base - 5), RIM);
        c.line((a + 7, base - 9), (a + 11, base - 5), RIM);
        c.line((a + 7, base - 1), (a + 11, base - 5), RIM);
        c.txt(
            a + 18,
            base,
            &c.fit(&self.target, BODY, x + width - a - 18),
            SILVER,
            BODY,
        );
    }

    fn inspect(
        &self,
        c: &mut Canvas,
        rect: Box2,
        focus: Option<Stage>,
        detail: bool,
        compact: bool,
    ) {
        let bounds = c.absolute(rect);
        c.tip = Some(Tooltip {
            source: bounds,
            title: self.action.clone(),
            accent: self.tone.color(),
            lines: Vec::new(),
            badge: None,
            more: None,
            peek: Some(Box::new(Peek {
                entry: self.clone(),
                bounds,
                focus,
                detail,
                compact,
            })),
        });
    }

    fn summary(&self, c: &mut Canvas, [x, y, w, h]: Box2, hot: bool) {
        let round = self.tone == Tone::Round;
        if hot || round {
            c.rect([x, y, w, h], if hot { 0xff423139 } else { 0xff322728 });
        }
        let mid = y + h / 2;
        let ink = self.tone.color();
        if round {
            c.diamond(x + 8, mid, 4, AMBER);
            self.names(c, x + 20, mid + 5, 82);
            let start = (c.width(BODY, &self.action) + 34).min(109);
            let names: Vec<_> = self.outcome.split('/').map(str::trim).collect();
            let mut shown = names.len();
            let mut scores = names.join(" / ");
            while shown > 1 && c.width(BODY, &scores) > w - start - 7 {
                shown -= 1;
                scores = format!(
                    "{}   +{} more",
                    names[..shown].join(" / "),
                    names.len() - shown
                );
            }
            c.txt(
                x + start,
                mid + 5,
                &c.fit(&scores, BODY, w - start - 7),
                SILVER,
                BODY,
            );
        } else {
            c.rect([x + 3, y + 5, 2, h - 10], ink);
            let budget = if self.actor.is_empty() {
                w / 2
            } else {
                (w / 2 - 5).min(160)
            };
            let result = c.fit(&self.outcome, BODY, budget);
            let available = w
                - 20
                - if result.is_empty() {
                    0
                } else {
                    c.width(BODY, &result) + 8
                };
            self.names(c, x + 12, mid + 5, available);
            if !self.target.is_empty() {
                let names = c.width(BODY, &self.actor) + 24 + c.width(BODY, &self.target);
                if names + 18 + c.width(BODY, &self.action) <= available {
                    c.txt(x + 12 + names + 12, mid + 5, &self.action, DIM, BODY);
                }
            }
            c.right(x + w - 6, mid + 5, &result, ink, BODY);
        }
    }

    fn history_row(&self, c: &mut Canvas, rect: Box2, detail: bool, index: usize) {
        let [x, y, w, h] = rect;
        let hot = c.zone(rect, Action::Block);
        let round = self.tone == Tone::Round;
        let ink = self.tone.color();
        if hot || round || index.is_multiple_of(2) {
            c.rect(
                rect,
                if hot {
                    0xff3d3039
                } else if round {
                    0xff322628
                } else {
                    0xff201e26
                },
            );
        }
        let base = y + h / 2 + 5;
        if round {
            c.diamond(x + 16, base - 5, 4, AMBER);
            self.names(c, x + 33, base, 115);
            c.txt(
                x + 157,
                base,
                &c.fit(&self.outcome, BODY, w - 170),
                SILVER,
                BODY,
            );
        } else {
            c.rect([x + 3, y + 6, 3, h - 12], ink);
            if self.round > 0 {
                c.center(x + 31, base, &self.round.to_string(), DIM, BODY);
            }
            if self.actor.is_empty() {
                self.names(
                    c,
                    x + 64,
                    base,
                    if self.checks.is_empty() { 753 } else { 360 },
                );
            } else {
                self.names(c, x + 64, y + 17, 357);
                if !self.target.is_empty() {
                    c.txt(x + 64, y + 34, &c.fit(&self.action, BODY, 357), DIM, BODY);
                }
            }
            c.right(
                x + w - 15,
                base,
                &c.fit(&self.outcome, BODY, 176),
                ink,
                BODY,
            );
        }
        let mut focus = None;
        if self.checks.first().is_some_and(|c| c.label == "Roll") {
            if hot && c.cursor.0 > 960 {
                focus = Some(Stage::Attack);
            }
        } else if !self.checks.is_empty() {
            for (stage, _, cx) in COLUMNS {
                let b = [cx - 51, y + 3, 102, h - 6];
                if let Some(check) = self.checks.iter().find(|r| r.stage == stage) {
                    if hot && inside(b, c.cursor) {
                        focus = Some(stage);
                        c.rect(b, 0xff1a171e);
                        c.rect([b[0] + 16, b[1] + b[3] - 2, 70, 1], check.ink());
                    }
                    c.center(cx, base, &check.count(), check.ink(), BODY);
                } else {
                    c.line((cx - 4, base - 5), (cx + 4, base - 5), EDGE);
                }
            }
        }
        if hot {
            self.inspect(c, rect, focus, detail, false);
        }
    }
}

impl Gate {
    pub(in crate::gate) fn recent_actions(&self, c: &mut Canvas, [x, y, w, h]: Box2) {
        let lines = self.log_lines();
        let range = window(self.feed.len(), lines, self.hud.log_scroll);
        let max = self.feed.len().saturating_sub(lines);
        if range.is_empty() {
            c.txt(x + 14, y + 58, "Actions will appear here.", DIM, BODY);
        }
        for (j, i) in range.clone().enumerate() {
            let r = [x + 7, y + 38 + j as i32 * ROW, w - 20, ROW];
            let hot = c.zone(r, Action::LogRow(i));
            let row = &self.feed[i];
            row.summary(c, r, hot);
            if hot {
                row.inspect(c, r, None, self.hud.labels, true);
            }
        }
        if max > 0 {
            let height = h - 48;
            let thumb = (height * lines as i32 / self.feed.len() as i32).max(10);
            let offset = (height - thumb) * range.start as i32 / max as i32;
            c.rect([x + w - 9, y + 40, 3, height], EDGE);
            c.rect([x + w - 9, y + 40 + offset, 3, thumb], SILVER);
        }
    }

    pub(in crate::gate) fn rolls(&self, c: &mut Canvas) {
        let range = window(self.feed.len(), PAGE, self.hud.scroll.max(0) as usize);
        c.txt(116, 134, "Combat log", IVORY, TITLE);
        c.right(
            1155,
            132,
            "Hover an action for its rolls, or a number for one roll.",
            DIM,
            BODY,
        );
        c.center(139, 160, "Round", DIM, BODY);
        c.txt(172, 160, "Action", SILVER, BODY);
        for (_, title, cx) in COLUMNS {
            c.center(cx, 160, title, SILVER, BODY);
        }
        c.right(1155, 160, "Outcome", SILVER, BODY);
        c.line((108, 168), (1170, 168), EDGE);
        if range.is_empty() {
            c.center(640, 348, "Your first action will appear here.", DIM, BODY);
        }
        for (j, i) in range.clone().enumerate() {
            self.feed[i].history_row(c, page_row(j), self.hud.labels, j);
        }
        c.line((108, 574), (1170, 574), EDGE);
        let count = self.feed.len();
        if range.start > 0 {
            c.button(
                [113, 596, 142, 38],
                "Earlier",
                Action::Scroll(PAGE as i32),
                false,
            );
        }
        if range.end < count {
            c.button(
                [867, 596, 142, 38],
                "Later",
                Action::Scroll(-(PAGE as i32)),
                false,
            );
            c.button(
                [1021, 596, 142, 38],
                "Latest",
                Action::Scroll(-(LIMIT as i32)),
                false,
            );
        }
        if count > 0 {
            let center = if range.end == count { 640 } else { 555 };
            c.center(
                center,
                604,
                &format!(
                    "{} - {}  of  {count}     /     Numbers show successes",
                    (range.start + 1).min(count),
                    range.end
                ),
                SILVER,
                BODY,
            );
            c.center(
                center,
                630,
                &format!(
                    "{}   Details           {}   Pin roll",
                    self.keys.name(Bind::Labels),
                    self.keys.name(Bind::Examine)
                ),
                DIM,
                BODY,
            );
        }
    }
}

#[derive(Clone)]
pub(in crate::gate) struct Peek {
    entry: Entry,
    bounds: Box2,
    focus: Option<Stage>,
    detail: bool,
    compact: bool,
}
