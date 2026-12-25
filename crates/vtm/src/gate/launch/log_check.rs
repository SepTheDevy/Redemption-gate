//! --verify --log-test with --story-test, or with an old --turn-test save.
//! Use the actual roll, mouse regions and hotkeys. Leave a playable copy in
//! the verifier's scratch directory without touching a player's profile.
use super::*;

#[derive(Default)]
pub(super) struct Probe {
    step: usize,
    row: usize,
    offset: usize,
    before: Vec<u8>,
    pub(super) complete: bool,
}

impl Probe {
    pub(super) fn active(&self, g: &Gate) -> bool {
        self.step != 0
            || (g.panel == Panel::World
                && !g.cinematic()
                && g.can_save_turn()
                && g.feed.iter().rev().any(combat_log::Entry::full_sequence))
    }
    pub(super) fn step(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
        shot: &mut Option<String>,
    ) -> Result<bool, String> {
        let hover = |input: &mut Input, (x, y)| input.inject(Injection::MouseMove { x, y }, t);
        let peek = || {
            g.hud
                .last_tip
                .as_ref()
                .is_some_and(|(_, tip)| tip.peek.is_some())
        };
        let history_point = |stage: Option<combat_log::Stage>| -> Result<(i32, i32), String> {
            let end = g.feed.len() - g.hud.scroll as usize;
            let index = self
                .row
                .checked_sub(end.saturating_sub(combat_log::PAGE))
                .ok_or("Log page lost selected roll")?;
            if index >= combat_log::PAGE || g.panel != Panel::Log {
                return Err("Failed to open inspected action".into());
            }
            let layout = g.layout();
            let (dx, dy) = layout.center();
            let (x, y) = combat_log::page_spot(index, stage);
            let (a, b) = layout.virtual_point((x + dx, y + dy));
            Ok((a.round() as i32, b.round() as i32))
        };
        let row = Action::LogRow(self.row);
        match self.step {
            0 => {
                self.row = g
                    .feed
                    .iter()
                    .rposition(combat_log::Entry::full_sequence)
                    .ok_or("Missing roll")?;
                g.write_turn(Path::new("target/mines-log-turn.json"))?;
                self.before = g.turn_snapshot()?;
                g.settings.log = true;
                g.settings.rows = 4;
                g.settings.log_size = [405, 244];
                g.hud.log_scroll = (g.feed.len() - self.row).saturating_sub(g.log_lines());
                self.offset = g.hud.log_scroll;
                *shot = Some("log-latest".into());
            }
            1 => {
                hover(input, position(g, row)?);
                *shot = Some("log-hover".into());
            }
            2 if !peek() => return Err("Compact action did not show a roll".into()),
            2 => click_action(g, input, row, t)?,
            3 => {
                park(g, input, (19, 21), t);
                *shot = Some("log-history".into());
            }
            4 => {
                hover(input, history_point(None)?);
                *shot = Some("log-sequence".into());
            }
            5 if !peek() => return Err("No roll sequence".into()),
            5 => {
                hover(input, history_point(Some(combat_log::Stage::Damage))?);
                *shot = Some("log-damage".into());
            }
            6 if !peek() => return Err("No individual roll".into()),
            6 => keypress(g, input, Bind::Examine, t),
            7 if g.hud.pinned.as_ref().is_none_or(|p| p.peek.is_none()) => {
                return Err("Pin failed".into());
            }
            7 => {
                hover(input, history_point(Some(combat_log::Stage::Soak))?);
                *shot = Some("log-pin".into());
            }
            8 => keypress(g, input, Bind::Examine, t),
            9 => {
                hover(input, history_point(None)?);
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: true,
                    },
                    t,
                );
                *shot = Some("log-detail".into());
            }
            10 => {
                if !g.hud.labels || !peek() {
                    return Err("Held Alt lost the roll".into());
                }
                input.inject(
                    Injection::Key {
                        dik: Dik::LMENU,
                        down: false,
                    },
                    t,
                );
                input.inject(Injection::Wheel { notches: 1 }, t);
                *shot = Some("log-earlier".into());
            }
            11 => {
                if g.feed.len() > combat_log::PAGE && g.hud.scroll == 0 {
                    return Err("Wheel did not page back".into());
                }
                if g.hud.scroll > 0 {
                    click_action(g, input, Action::Scroll(-160), t)?;
                }
            }
            12 => {
                if g.hud.scroll != 0 {
                    return Err("Latest did not reset the page".into());
                }
                if self.row >= g.feed.len().saturating_sub(combat_log::PAGE) {
                    hover(input, history_point(Some(combat_log::Stage::Attack))?);
                    *shot = Some("log-attack".into());
                } else {
                    // The last full sequence can precede the latest page.
                    // That earlier roll is still selected in the compact log.
                    park(g, input, (9, 362), t);
                }
            }
            13 => press(input, Dik::ESCAPE, t),
            14 => {
                hover(input, position(g, row)?);
                input.inject(Injection::Wheel { notches: 1 }, t);
            }
            15 => {
                let max = g.feed.len().saturating_sub(g.log_lines());
                if g.hud.log_scroll != (self.offset + 2).min(max) {
                    return Err("Compact wheel did not show earlier actions".into());
                }
                input.inject(Injection::Wheel { notches: -1 }, t);
            }
            16 => {
                // Use the narrow four-row layout that exposed the clipping.
                g.settings.log_size = [280, 269];
                self.row = g
                    .feed
                    .iter()
                    .rposition(combat_log::Entry::is_round)
                    .ok_or("Missing initiative")?;
                g.hud.log_scroll = (g.feed.len() - self.row).saturating_sub(g.log_lines());
                park(g, input, (9, 362), t);
            }
            17 => {
                hover(input, position(g, row)?);
                *shot = Some("log-initiative".into());
            }
            18 | 19 => {
                let card = g
                    .hud
                    .hover
                    .as_ref()
                    .ok_or("Missing round on the way to its card")?;
                let [x, y, w, h] = card.frame.rect;
                let (mx, my) = if self.step == 18 {
                    let ([_, ty, _, th], _) = g
                        .hud
                        .regions()
                        .find(|(_, a)| *a == row)
                        .ok_or("Missing round row")?;
                    (x + w + 5, ty + th / 2)
                } else {
                    (x + w - 15, y + h / 2)
                };
                let (ax, ay) = g.layout().virtual_point((mx, my));
                hover(input, (ax.round() as i32, ay.round() as i32));
                if self.step == 19 {
                    *shot = Some("log-initiative-detail".into());
                }
            }
            20 => {
                if !g
                    .hud
                    .last_tip
                    .as_ref()
                    .is_some_and(|(a, t)| *a == Action::Block && t.peek.is_some())
                {
                    return Err("Moving left did not enter the roll".into());
                }
                let [_, top, _, height] = g.hud.hover.as_ref().unwrap().frame.rect;
                if top + height > g.dock_top() + g.layout().dy {
                    return Err("Expanded initiative covers the hotbar".into());
                }
                g.hud.hover.as_mut().unwrap().elapse(1500);
                input.inject(Injection::Wheel { notches: -1 }, t);
            }
            21 => {
                if !peek() {
                    return Err("Pointer inside the roll timed out".into());
                }
                park(g, input, (9, 362), t);
            }
            22 => {
                let card = g
                    .hud
                    .hover
                    .as_mut()
                    .ok_or("No grace when leaving the card")?;
                card.elapse(1000);
            }
            23 => {
                if g.hud.hover.is_some() {
                    return Err(format!(
                        "Roll stayed open after the grace period. Hovering {:?}",
                        g.hud.last_tip.as_ref().map(|(a, t)| (a, t.title.as_str()))
                    ));
                }
                if g.panel != Panel::World
                    || g.hud.pinned.is_some()
                    || self.before != g.turn_snapshot()?
                {
                    return Err("Examining a roll changed the turn or retained input".into());
                }
                self.complete = true;
                println!(
                    "Verified chronological combat log, left hover, initiative detail, timed exit, pin, Alt, scroll, and unchanged turn."
                );
                return Ok(true);
            }
            _ => unreachable!(),
        }
        self.step += 1;
        Ok(false)
    }
}
