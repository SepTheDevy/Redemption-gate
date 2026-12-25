use super::*;

const WIDTH: i32 = 390;
const PER_LINE: usize = 15;
enum Line<'a> {
    Text(String, u32),
    Pool(String, String),
    Step(usize, &'a Check),
    Dice(&'a Check, usize, &'a str),
    Gap,
}

impl Line<'_> {
    fn height(&self) -> i32 {
        match self {
            Self::Text(..) => 18,
            Self::Pool(..) => 21,
            Self::Step(..) => 28,
            Self::Dice(..) => 25,
            Self::Gap => 4,
        }
    }
    fn draw(&self, c: &mut Canvas, x: i32, y: i32) {
        match self {
            Self::Text(text, color) => c.txt(x + 15, y + 14, text, *color, BODY),
            Self::Pool(traits, pool) => {
                c.txt(x + 15, y + 14, traits, SILVER, BODY);
                c.right(x + WIDTH - 15, y + 14, pool, DIM, BODY);
            }
            Self::Gap => {}
            Self::Step(n, check) => {
                c.line((x + 14, y + 1), (x + WIDTH - 14, y + 1), EDGE);
                c.center(x + 23, y + 20, &n.to_string(), AMBER, BODY);
                if c.width(BODY, &check.label) <= 102 {
                    c.txt(x + 40, y + 20, &check.label, IVORY, BODY);
                } else {
                    c.txt(x + 40, y + 20, &format!("{:?}", check.stage), IVORY, BODY);
                }
                if !check.roll.dice.is_empty() && check.difficulty > 0 {
                    c.txt(
                        x + 149,
                        y + 20,
                        &format!("Difficulty {}", check.difficulty),
                        DIM,
                        BODY,
                    );
                }
                c.right(x + WIDTH - 15, y + 20, &check.outcome(), check.ink(), BODY);
            }
            Self::Dice(check, row, name) => {
                let r = &check.roll;
                let start = row * PER_LINE;
                let base = check.base_pool();
                let shown = r.dice.len().saturating_sub(start);
                if shown <= PER_LINE && (shown as i32 * 24) + c.width(BODY, name) <= WIDTH - 43 {
                    c.right(x + WIDTH - 15, y + 16, name, DIM, BODY);
                }
                for (i, &d) in r.dice.iter().skip(start).take(PER_LINE).enumerate() {
                    let extra = start + i >= base;
                    let (fill, color) = if d == 1 {
                        (0xff53222e, RED)
                    } else if d >= check.difficulty {
                        (0xff1a4042, MINT)
                    } else {
                        (0xff2b2931, DIM)
                    };
                    let l = x + 15 + i as i32 * 24;
                    let rect = [l, y, 22, 21];
                    c.rect(rect, fill);
                    c.border(rect, if extra { AMBER } else { shade(color, 0.54) });
                    c.center(l + 11, y + 16, &d.to_string(), color, BODY);
                }
            }
        }
    }
}

impl Check {
    /// Fire does one level without a roll. Whether that is an aggravated or a
    /// lethal one depends on the victim and stands in the row's own result.
    pub(in crate::gate::combat_log) fn outcome(&self) -> String {
        if self.roll.botch {
            "Botch".into()
        } else if self.label == "Fire" && self.roll.dice.is_empty() {
            "1 fire".into()
        } else {
            successes(self.total())
        }
    }

    // The base pool is the original dice, before any exploding tens.
    pub(in crate::gate::combat_log) fn base_pool(&self) -> usize {
        self.roll
            .dice
            .len()
            .saturating_sub(usize::from(self.roll.extra_dice))
    }

    pub(in crate::gate::combat_log) fn pool_description(&self) -> (&str, &str) {
        let source = self.source.as_str();
        let (base, details) = source.split_once("   /   ").unwrap_or((source, ""));
        // Earlier saves stored the incoming damage beside the soak pool.
        let base = if self.stage == Stage::Soak {
            base.split_once(" / ").map_or(base, |(traits, _)| traits)
        } else {
            base
        };
        let details = details
            .split_once("   /   ")
            .map_or(details, |(_, parts)| parts);
        (base, details)
    }

    pub(in crate::gate::combat_log) fn explanations(&self) -> Vec<String> {
        let r = &self.roll;
        let mut notes = Vec::new();
        if r.extra_dice == 1 {
            notes.push("A 10 gave one extra die.".into());
        } else if r.extra_dice > 1 {
            notes.push(format!("{0} tens gave {0} extra dice.", r.extra_dice));
        } else if !r.dice.is_empty() {
            // Specialties add successes, whereas exploding tens add dice.
            let rolled = r.dice.iter().filter(|&&d| d >= self.difficulty).count();
            let earned = usize::from(r.successes) + usize::from(r.cancelled);
            let extra =
                earned.saturating_sub(rolled + usize::from(r.willpower) + usize::from(r.potence));
            if extra > 0 {
                notes.push("Specialty made each 10 count twice.".into());
            }
        }
        let ones = r.dice.iter().filter(|&&d| d == 1).count();
        if r.botch {
            notes.push("A 1 with no scoring dice caused a botch.".into());
        } else if r.cancelled == 1 && ones == 1 {
            notes.push("A 1 cancelled one success.".into());
        } else if r.cancelled > 0 {
            notes.push(format!("{ones} ones cancelled {}.", successes(r.cancelled)));
        }
        if r.willpower {
            notes.push("Willpower added one guaranteed success.".into());
        }
        if r.potence > 0 {
            notes.push(format!("Potence guaranteed {}.", successes(r.potence)));
        }
        if self.automatic > 0 {
            notes.push(format!("Fortitude added {}.", successes(self.automatic)));
        }
        notes
    }
}

fn wrap(lines: &mut Vec<Line<'_>>, c: &Canvas, s: &str, ink: u32) {
    lines.extend(
        c.wrap(s, BODY, WIDTH - 32)
            .into_iter()
            .map(|line| Line::Text(line, ink)),
    );
}

impl Peek {
    pub(in crate::gate) fn expand(&mut self) {
        self.detail = true;
    }
    pub(in crate::gate) fn same_focus(&self, other: &Self) -> bool {
        self.focus == other.focus && self.entry.round == other.entry.round
    }
    fn header_fits(&self, c: &Canvas) -> bool {
        let e = &self.entry;
        let result = if e.tone == Tone::Round {
            0
        } else {
            c.width(BODY, &e.outcome)
        };
        let name = if e.actor.is_empty() {
            c.width(BODY, &e.action)
        } else if e.target.is_empty() {
            c.width(BODY, &format!("{}   {}", e.actor, e.action))
        } else {
            c.width(BODY, &e.actor) + 24 + c.width(BODY, &e.target)
        };
        name + result <= WIDTH - 40
    }
    fn content<'a>(&'a self, c: &Canvas) -> Vec<Line<'a>> {
        let e = &self.entry;
        let mut lines = Vec::new();
        let full_header = self.header_fits(c);
        if e.tone == Tone::Round {
            lines.push(Line::Text(
                "Initiative     Die + rating - penalties".into(),
                AMBER,
            ));
            if e.notes.is_empty() {
                wrap(&mut lines, c, &e.outcome, SILVER);
            }
        } else if !full_header {
            let names = if e.target.is_empty() {
                e.actor.clone()
            } else {
                format!("{}  vs  {}", e.actor, e.target)
            };
            if !names.is_empty() {
                wrap(&mut lines, c, &names, IVORY);
            }
            wrap(&mut lines, c, &e.action, DIM);
            if !e.outcome.is_empty() {
                wrap(&mut lines, c, &e.outcome, e.tone.color());
            }
        } else if !e.target.is_empty() {
            wrap(&mut lines, c, &e.action, DIM);
        }
        let detailed = self.detail || self.focus.is_some();
        for (i, check) in e.checks.iter().enumerate() {
            if self.focus.is_some_and(|s| check.stage != s) {
                continue;
            }
            lines.push(Line::Step(i + 1, check));
            if c.width(BODY, &check.label) > 102 {
                wrap(&mut lines, c, &check.label, IVORY);
            }
            let (traits, details) = check.pool_description();
            if !traits.is_empty() {
                let n = check.base_pool();
                let pool = match n {
                    0 => String::new(),
                    1 => "1 die".into(),
                    _ => format!("{n} dice"),
                };
                if c.width(BODY, traits) + c.width(BODY, &pool) + 12 <= WIDTH - 30 {
                    lines.push(Line::Pool(traits.into(), pool));
                } else if n > 0 {
                    wrap(&mut lines, c, &format!("{pool}   /   {traits}"), SILVER);
                } else {
                    wrap(&mut lines, c, traits, SILVER);
                }
            }
            for row in 0..check.roll.dice.len().div_ceil(PER_LINE) {
                lines.push(Line::Dice(check, row, e.roller(check.stage)));
            }
            if self.focus.is_some() && !check.roll.dice.is_empty() && check.difficulty > 0 {
                let rule = if check.difficulty == 10 {
                    "Only a 10 scores a success.".into()
                } else {
                    format!("Each die showing {} or higher scores.", check.difficulty)
                };
                wrap(&mut lines, c, &rule, DIM);
            }
            for note in check.explanations() {
                wrap(&mut lines, c, &note, AMBER);
            }
            if detailed && !details.is_empty() {
                wrap(&mut lines, c, details, DIM);
            }
            if self.focus.is_none()
                && let Some(net) = e.net(check)
            {
                wrap(&mut lines, c, &net, MINT);
            }
            lines.push(Line::Gap);
        }
        if self.focus.is_none() {
            for note in &e.notes {
                if e.tone == Tone::Round
                    && let Some(roll) = super::super::initiative::RollNote::parse(note)
                {
                    lines.push(Line::Gap);
                    let total = roll.score.to_string();
                    if c.width(BODY, &roll.name) + c.width(BODY, &total) + 10 <= WIDTH - 32 {
                        lines.push(Line::Pool(roll.name.clone(), total));
                    } else {
                        wrap(&mut lines, c, &format!("{}   {total}", roll.name), IVORY);
                    }
                    if detailed {
                        wrap(&mut lines, c, &roll.rating_line(), DIM);
                    }
                    wrap(&mut lines, c, &roll.equation(detailed), MINT);
                } else if note.trim_end_matches('.') != e.action {
                    wrap(&mut lines, c, note, SILVER);
                }
            }
        }
        lines
    }

    pub(in crate::gate) fn draw(
        &self,
        c: &mut Canvas,
        frame: &mut TipFrame,
        unpin: Option<&str>,
        tray: Option<i32>,
        pinned: Option<Box2>,
    ) {
        let [_, _, width, height] = c.whole();
        let bounds = c.card(Some(self.bounds)).unwrap_or_default();
        let [left, top, _, row_height] = bounds;
        let lines = self.content(c);
        let footer = if unpin.is_some() { 22 } else { 0 };
        let heights: Vec<_> = lines.iter().map(Line::height).collect();
        let base = 45 + footer;
        let bottom = tray.filter(|&y| y >= 190).unwrap_or(height).min(height);
        let h = (base + heights.iter().sum::<i32>()).min(bottom - 16);
        let visible = frame.visible(&heights, h - base);
        let (x, y) = if unpin.is_some() {
            (92, 147)
        } else if self.compact {
            (left - WIDTH - 12, top + row_height / 2 - h / 2)
        } else {
            let x = (c.cursor.0 - WIDTH / 2).clamp(8, (width - WIDTH - 8).max(8));
            if top > h + 18 {
                (x, top - h - 10)
            } else if top + row_height + 10 + h < height - 8 {
                (x, top + row_height + 10)
            } else if c.cursor.0 > width / 2 {
                (left + 5, top - h / 2)
            } else {
                (left + bounds[2] - WIDTH - 5, top - h / 2)
            }
        };
        let rect = frame.place(c, [x, y, WIDTH, h], pinned, bottom);
        let [x, y, _, _] = rect;
        let e = &self.entry;
        let accent = e.tone.color();
        c.panel(rect);
        c.rect([x + 6, y + 6, WIDTH - 12, 26], 0xff261e26);
        c.rect([x + 6, y + 6, 3, 26], accent);
        if self.header_fits(c) {
            let result = if e.tone == Tone::Round {
                ""
            } else {
                e.outcome.as_str()
            };
            e.names(c, x + 15, y + 24, WIDTH - 40 - c.width(BODY, result));
            c.right(x + WIDTH - 15, y + 24, result, accent, BODY);
        } else {
            c.txt(x + 15, y + 24, "Combat log", accent, BODY);
        }
        let mut next = y + 35;
        for line in &lines[visible] {
            line.draw(c, x, next);
            next += line.height();
        }
        frame.scrollbar(c, 35, footer, lines.len());
        if let Some(key) = unpin {
            c.right(
                x + WIDTH - 15,
                y + h - 10,
                &format!("[{key}]  Unpin"),
                DIM,
                BODY,
            );
        }
    }
}
