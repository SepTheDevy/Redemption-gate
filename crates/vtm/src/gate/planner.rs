//! Compose a declaration without spending movement, rolling dice or mutating the turn.
//! A saved shortcut is a template and never carries an actor ID between encounters.
use super::{canvas::*, turns::Maneuver, *};
mod defense;
pub(super) use defense::RESPONSE_H;
mod view;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Draft {
    series: Series,
    target: Option<usize>,
    page: u8,
    focus: Option<usize>,
    origin: Option<Panel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edit {
    Add(Step),
    Inspect(usize),
    Remove(usize),
    Swap(usize, usize),
    Target(i32),
    Page(u8),
    Reset,
    Pin,
    Bind(usize),
    Declare,
}

impl Step {
    pub(super) fn icon(self) -> &'static str {
        let p = match self {
            Self::Attack(Attack::Riposte, _) => return "DaggerThornsIcon",
            Self::Attack(k, _) => Plan::Single(k),
            Self::Guard(d) => Plan::Guard(d),
            Self::Rise => Plan::Rise(false),
            Self::Reload => Plan::Reload(false),
            Self::Draw => Plan::Ready(false),
        };
        bar::plan_icon(p, maneuvers::entry(p).map_or(Item::Sword, |e| e.3))
    }
}

impl Series {
    pub(super) fn count(self) -> usize {
        self.0.iter().flatten().count()
    }
    pub(super) fn name(self) -> String {
        self.0
            .into_iter()
            .flatten()
            .map(Step::label)
            .collect::<Vec<_>>()
            .join(" + ")
    }
    pub(super) fn appended(mut self, step: Step) -> Option<Self> {
        *self.0.iter_mut().find(|s| s.is_none())? = Some(step);
        Some(self)
    }
    pub(super) fn single(self) -> Option<Plan> {
        if self.count() != 1 {
            return None;
        }
        Some(match self.0[0]? {
            Step::Guard(d) => Plan::Guard(d),
            Step::Attack(k, _) => Plan::Single(k),
            Step::Rise => Plan::Rise(false),
            Step::Reload => Plan::Reload(false),
            Step::Draw => Plan::Ready(false),
        })
    }
}

impl Draft {
    fn attacks(self) -> &'static [Attack] {
        use Attack::*;
        match self.page {
            1 => &[Punch, Kick, Tackle, Clinch, Hold],
            2 => &[Shot, Throw, Impale, Water],
            _ => &[Strike, Great, Sweep, Disarm, Stake],
        }
    }

    fn palette(self, index: usize, bag: &inventory::Bag) -> Step {
        if self.page == 2
            && let Some(g) = bag.gun()
        {
            if index == 4 {
                return Step::Reload;
            }
            let attack = match index {
                6 => Some(g.shot(FireMode::Single)),
                7 if g.profile().automatic => Some(g.shot(FireMode::Burst)),
                8 if bag.second().is_some() => Some(Attack::called(
                    Delivery::Bullet(Fire {
                        gun: bag.second().unwrap(),
                        mode: FireMode::Single,
                        off: true,
                    }),
                    Location::Body,
                    false,
                )),
                7 => Some(Attack::Throw),
                8 => Some(Attack::Punch),
                _ => None,
            };
            if let Some(k) = attack {
                return Step::Attack(k, self.target);
            }
        }

        match index {
            0 => Step::Guard(Defense::Parry(0)),
            1 => Step::Guard(Defense::Dodge(0)),
            2 => Step::Guard(Defense::Block(0)),
            3 => Step::Rise,
            4 => Step::Draw,
            5 => Step::Attack(Attack::Riposte, self.target),
            n => Step::Attack(self.attacks()[n - 6], self.target),
        }
    }

    pub(super) fn steps(self) -> Series {
        self.series
    }

    pub(super) fn with_attack(self, k: Attack, to: usize) -> Option<(Series, usize)> {
        Some((
            self.series.appended(Step::Attack(k, Some(to)))?,
            self.series.count(),
        ))
    }
    pub(super) fn add_attack(&mut self, k: Attack, to: usize) {
        if let Some((series, _)) = self.with_attack(k, to) {
            self.series = series;
        }
    }
    fn shortcut(self) -> Option<Plan> {
        let plan = self
            .series
            .single()
            .unwrap_or_else(|| Plan::Series(self.series.template()));
        bar::can_pin(plan).then_some(plan)
    }
    fn slot(self) -> Option<usize> {
        if let Some(Panel::Customize(_, slot)) = self.origin {
            slot
        } else {
            None
        }
    }
    pub(super) fn close(self) -> Panel {
        self.origin.unwrap_or(Panel::World)
    }
}

fn roll_text((dice, difficulty): (u8, u8)) -> String {
    if (dice, difficulty) == (0, 0) {
        "Automatic".into()
    } else {
        format!(
            "{dice} {} at {difficulty}",
            if dice == 1 { "die" } else { "dice" }
        )
    }
}

impl Gate {
    pub(super) fn planner_key(&mut self, h: &Handle, key: Dik) -> bool {
        let pos = self.draft.focus.unwrap_or(0);
        let n = 6 + self.draft.attacks().len();
        let focus = match key {
            Dik::RIGHT => (pos + 1) % n,
            Dik::LEFT => (pos + n - 1) % n,
            Dik::UP if pos < 3 => (9 + pos).min(n - 1),
            Dik::UP => pos - 3,
            Dik::DOWN if pos >= 9 => pos % 3,
            Dik::DOWN => (pos + 3).min(n - 1),
            Dik::PRIOR | Dik::NEXT => {
                self.draft.page = (self.draft.page + if key == Dik::NEXT { 1 } else { 2 }) % 3;
                6
            }
            Dik::BACK => {
                let i = self.draft.series.count().saturating_sub(1);
                self.act(h, Action::Compose(Edit::Remove(i)));
                pos
            }
            Dik::SPACE => {
                let step = self.draft.palette(pos, &self.campaign.bag);
                self.act(h, Action::Compose(Edit::Add(step)));
                pos
            }
            _ => return false,
        };
        self.draft.focus = Some(focus);
        self.hud.pinned = None;
        true
    }

    pub(super) fn start_draft(&mut self) {
        let origin =
            matches!(self.panel, Panel::Maneuvers(_) | Panel::Customize(..)).then_some(self.panel);
        self.draft = Draft {
            target: self.plan_target(),
            page: if self.campaign.bag.ranged && !self.hero().wolf_form() {
                2
            } else {
                0
            },
            origin,
            ..Default::default()
        };
    }

    pub(super) fn draft_targets(&self) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|&i| i >= self.team() && self.units[i].alive() && self.units[i].engaged)
            .collect()
    }

    pub(super) fn next_draft_target(&self, current: Option<usize>, delta: i32) -> Option<usize> {
        let choices = self.draft_targets();
        if choices.is_empty() {
            return None;
        }
        let at = choices
            .iter()
            .position(|&i| Some(i) == current)
            .map_or(0, |i| {
                (i as i32 + delta).rem_euclid(choices.len() as i32) as usize
            });
        Some(choices[at])
    }

    fn draft_valid(&self) -> Result<(), &'static str> {
        self.row_valid(self.draft.series)
    }
    /// Whether these moves can be declared now, also a single one.
    pub(super) fn row_valid(&self, series: Series) -> Result<(), &'static str> {
        if series.count() == 0 {
            return Err("Choose a move to begin.");
        }
        if self.phase == Phase::Explore {
            return Err("You can save a plan here. Declare it during combat.");
        }
        if self.rules.extra.is_some() {
            return Err("Finish your declared follow-up first.");
        }
        let p = series.single().unwrap_or(Plan::Series(series));
        self.series_preview(series)?;
        if let Plan::Single(k) = p
            && let Some(Step::Attack(_, Some(i))) = series.0[0]
        {
            return if self.ready() && self.possible(k, i) {
                Ok(())
            } else {
                Err(self.plan_reason(p))
            };
        }
        if self.can_plan(p) {
            Ok(())
        } else {
            Err(self.plan_reason(p))
        }
    }

    /// Does these moves in this turn, or says why not.
    pub(super) fn declare_row(&mut self, h: &Handle, series: Series) -> Result<(), &'static str> {
        self.row_valid(series)?;
        if series.count() == 1
            && let Some(Step::Attack(_, Some(i))) = series.0[0]
        {
            self.target = Some(i);
        }
        self.declare(h, series.single().unwrap_or(Plan::Series(series)));
        Ok(())
    }

    pub(super) fn edit_draft(&mut self, h: &Handle, edit: Edit) {
        self.hud.bar_message.clear();
        let series = self.draft.series;
        let n = series.count();
        match edit {
            Edit::Page(page) if page < 3 => {
                self.draft.page = page;
                self.draft.focus = None;
            }
            Edit::Target(d) => self.draft.target = self.next_draft_target(self.draft.target, d),
            Edit::Add(step) => {
                if n < series.0.len()
                    && let Step::Attack(k, Some(i)) = step
                    && self.aim_at(i, k, targeting::Origin::Planner)
                {
                    return;
                }
                if let Some(s) = series.appended(step) {
                    self.draft.series = s;
                } else {
                    self.hud.bar_message = "Remove a step before adding another.".into();
                }
            }
            Edit::Inspect(i) if i < n => {
                if let Some(Step::Attack(k, to)) = series.0[i] {
                    let target = self.next_draft_target(to.or(self.draft.target), 1);
                    self.draft.series.0[i] = Some(Step::Attack(k, target));
                }
            }
            Edit::Swap(i, j) if i < n && j < n => self.draft.series.0.swap(i, j),
            Edit::Remove(i) if i < n => {
                self.draft.series.0[i] = None;
                self.draft.series.0[i..].rotate_left(1);
            }
            Edit::Reset => self.draft.series = Series::default(),
            Edit::Pin | Edit::Bind(_) => {
                let Some(plan) = self.draft.shortcut() else {
                    self.hud.bar_message = "Choose a valid combination of moves to save.".into();
                    return;
                };
                if let Edit::Bind(i) = edit {
                    if i < 12 {
                        let same = self.keys.override_plan(Bind::numbered(i)) == Some(plan);
                        self.set_slot(i, (!same).then_some(plan));
                    }
                } else {
                    let slot = self.draft.slot();
                    let old = std::mem::take(&mut self.note);
                    self.edit_pin(plan, slot);
                    self.hud.bar_message = std::mem::replace(&mut self.note, old);
                    if slot.is_some() {
                        self.panel = Panel::World;
                    }
                }
            }
            Edit::Declare => {
                if let Err(why) = self.declare_row(h, series) {
                    self.hud.bar_message = why.to_owned();
                }
            }
            _ => {}
        }
    }

    pub(super) fn series_odds(&self, s: Series) -> String {
        match self.series_preview(s) {
            Ok(rolls) => rolls
                .into_iter()
                .map(roll_text)
                .collect::<Vec<_>>()
                .join("  /  "),
            Err(why) => why.into(),
        }
    }

    pub(super) fn planner_hint(&self, cmd: Action, detail: bool) -> Vec<String> {
        let series = self.draft.series;
        let mut lines = match cmd {
            Action::Compose(Edit::Add(step)) => {
                let Some(next) = series.appended(step) else {
                    return vec![
                        "All four steps are filled. Remove a step to edit the plan.".into(),
                    ];
                };
                let mut lines = self.step_hint(next, series.count(), detail);
                if let Err(why) = self.series_preview(next) {
                    lines.insert(0, why.into());
                }
                lines
            }
            Action::Compose(Edit::Inspect(i)) if i < series.count() => {
                let mut lines = self.step_hint(series, i, detail);
                if matches!(series.0[i], Some(Step::Attack(..))) && self.draft_targets().len() > 1 {
                    lines.push("Click the row to cycle this attack's target.".into());
                }
                lines
            }
            Action::Plan(Plan::Series(_)) | Action::Compose(Edit::Declare | Edit::Pin) => {
                let s = match cmd {
                    Action::Plan(Plan::Series(s)) => s,
                    _ => series,
                };
                if s.count() == 0 {
                    return vec!["Start with a move on the left.".into()];
                }
                let mut lines = vec![];
                let preview = self.series_preview(s);
                if let Err(why) = &preview {
                    lines.push((*why).into());
                }
                for (i, step) in s.0.into_iter().flatten().enumerate() {
                    let cost = preview
                        .as_ref()
                        .ok()
                        .and_then(|v| v.get(i))
                        .copied()
                        .map_or_else(
                            || String::from(""),
                            |v| format!("    /    {}", roll_text(v)),
                        );
                    lines.push(format!("{}.  {}{}", i + 1, step.label(), cost));
                    if detail && let Some(l) = self.step_hint(s, i, false).first() {
                        lines.push(l.clone());
                    }
                }
                lines.push(self.sequence_summary(s).into());
                if preview.is_ok() {
                    lines.extend(self.relic_words(Plan::Series(s), self.plan_target()));
                }
                if matches!(cmd, Action::Compose(Edit::Pin) | Action::Plan(_)) {
                    lines.push(
                        "Saved plans use your current target or the incoming attacker.".into(),
                    );
                }
                lines
            }
            _ => return vec![],
        };
        if detail
            && !lines
                .iter()
                .any(|l| l.starts_with("V20 ") || l.contains("346"))
        {
            lines.push("Dark Ages 20th   /   pp. 322, 343-346".into());
        }
        lines
    }
    pub(super) fn sequence_summary(&self, s: Series) -> &'static str {
        self.series_note(s).unwrap_or_else(|| sequence_summary(s))
    }
}

pub(super) const LATER: &str = "Later attacks resolve after the initiative order.";
fn sequence_summary(series: Series) -> &'static str {
    if series.count() == 0 {
        "Pick a move. No dice roll until you use it."
    } else if !series.template().valid_template() && series.count() > 1 {
        "Check the action order before declaring."
    } else if series.full_defense() {
        "Full defense. Each later defense loses one more die."
    } else if series.count() == 1 {
        "One action. No multiple-action penalties."
    } else if series
        .0
        .iter()
        .flatten()
        .any(|s| matches!(s, Step::Attack(Attack::Riposte, _)))
    {
        "Riposte needs a successful defense against that attacker."
    } else if matches!(series.0[0], Some(Step::Draw | Step::Rise)) {
        "If preparation fails, you lose the remaining actions."
    } else if series.0[1..]
        .iter()
        .flatten()
        .any(|s| matches!(s, Step::Attack(..)))
    {
        LATER
    } else {
        "Each reserved defense answers one incoming attack."
    }
}
