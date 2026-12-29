//! The clock of a fight.
//!
//! A picture brings some time. Here it is spent on one wait or walk after the
//! other until nothing is left, so a fight takes as long at 30 pictures per
//! second as at 240. Turns of others can run faster, never an answer of the player.
use super::super::super::*;
use super::pace;

/// The place of the choice in the display settings.
const FOES: canvas::Box2 = [858, 162, 198, 36];
/// Waits and walks one picture can finish. Only a mistake in the rules needs more.
const BEATS: usize = 64;

#[derive(Default)]
pub(in crate::gate) struct Tempo {
    /// What the last wait or walk left of its time.
    pub spare: u32,
    /// Thousandths of a millisecond that the last picture could not spend.
    part: u64,
    /// This turn of a foe runs faster.
    hurry: bool,
    /// How long the key of End Turn is down, and whether it has served already.
    held: u32,
    served: bool,
    /// Real time until a press of End Turn counts again.
    quiet: u32,
    /// Some clips do not run at their own speed.
    rated: bool,
}

impl Gate {
    /// A replay should wait for the same double-press protection as a player.
    pub(in crate::gate) fn end_key_ready(&self) -> bool {
        self.tempo.quiet == 0
    }

    /// True while somebody acts whom the player does not command.
    pub(in crate::gate) fn others_act(&self) -> bool {
        match self.phase {
            Phase::Enemy | Phase::Ally => true,
            Phase::Resolve => {
                self.pending.as_ref().map_or(self.current(), |p| p.who) >= self.team()
            }
            _ => false,
        }
    }

    /// Fight time in one second of real time, in milliseconds.
    fn rate(&self) -> u32 {
        if !self.others_act() {
            return 1_000;
        }
        let hurry = if self.tempo.hurry { pace::HURRY } else { 1 };
        pace::SPEEDS[self.settings.foes.min(pace::SPEEDS.len() - 1)].1 * hurry
    }

    /// The same time for the figures of the others.
    pub(in crate::gate) fn foe_time(&self, dt: u32) -> u32 {
        (u64::from(dt) * u64::from(self.rate()) / 1_000) as u32
    }

    /// Spends the time of one picture.
    pub(in crate::gate) fn play(&mut self, h: &Handle, dt: u32) {
        self.look_around(h, dt);
        if self.phase == Phase::Explore {
            self.beat(h, dt);
            return;
        }
        let mut left = u64::from(dt) * 1_000;
        for _ in 0..BEATS {
            self.settle_down();
            let rate = u64::from(self.rate());
            let time = left * rate / 1_000 + std::mem::take(&mut self.tempo.part);
            self.beat(h, (time / 1_000) as u32);
            let spare = u64::from(std::mem::take(&mut self.tempo.spare));
            if spare == 0 {
                self.tempo.part = time % 1_000;
                break;
            }
            if !self.still_plays() {
                break;
            }
            left = (spare * 1_000 + time % 1_000) * 1_000 / rate;
        }
        self.settle_down();
    }

    /// Something still plays that needs no answer.
    fn still_plays(&self) -> bool {
        self.world_runs()
            && self.reload.is_none()
            && !self.exit
            && !self.cinematic()
            && !matches!(self.phase, Phase::Explore | Phase::Defeat)
            && (self.walk.is_some()
                || self.timer > 0
                || self.rules.loading.is_some()
                || !self.waking.1.is_empty()
                || matches!(self.phase, Phase::Enemy | Phase::Ally | Phase::Resolve))
    }

    /// A question or the own turn ends the hurry.
    fn settle_down(&mut self) {
        if self.tempo.hurry && matches!(self.phase, Phase::React | Phase::Player | Phase::Explore) {
            self.tempo.hurry = false;
            self.tempo.served = true;
        }
    }

    /// The key or button of End Turn went down. True when this press may not end a turn.
    pub(in crate::gate) fn end_pressed(&mut self) -> bool {
        if self.panel != Panel::World || self.phase == Phase::Explore {
            return false;
        }
        if self.others_act() {
            if self.tempo.quiet == 0 || self.tempo.hurry {
                self.tempo.hurry = true;
                self.tempo.quiet = pace::QUIET;
                self.note = "Their turn runs faster.".into();
            }
            return true;
        }
        let nervous = self.tempo.quiet > 0;
        self.tempo.quiet = pace::QUIET;
        if nervous && !self.queue.waiting() {
            self.note = "Too soon after the last press. Press again.".into();
        }
        nervous
    }

    /// Once in every picture: `down` tells whether the key of End Turn is held.
    pub(in crate::gate) fn watch_end_key(&mut self, down: bool, dt: u32) {
        self.tempo.quiet = self.tempo.quiet.saturating_sub(dt);
        if !down {
            self.tempo.held = 0;
            self.tempo.served = false;
            return;
        }
        self.tempo.held = self.tempo.held.saturating_add(dt);
        if self.tempo.held >= pace::HOLD && !self.tempo.served && self.others_act() {
            self.tempo.hurry = true;
        }
    }

    /// The clips of the others keep step with their turn. Own figures never change speed.
    pub(in crate::gate) fn set_clip_rates(&mut self, h: &Handle) {
        let rate = self.rate();
        if rate == 1_000 && !self.tempo.rated {
            return;
        }
        self.tempo.rated = rate != 1_000;
        let foes = self.units.iter().skip(self.team()).filter(|u| u.engaged);
        let ally = self.ally.as_ref().map(|a| a.id());
        let ids: Vec<i32> = foes.map(|u| u.id).chain(ally).collect();
        h.run(|r, _| r.clip_rates.clear());
        if rate == 1_000 {
            return;
        }
        for id in ids {
            h.on(id, |r, k, _| r.clip_rates.insert(k, rate as f32 / 1_000.));
        }
    }

    /// One line of the display settings until the new settings exist.
    pub(in crate::gate) fn foes_choice(&self, c: &mut canvas::Canvas) {
        let now = self.settings.foes.min(pace::SPEEDS.len() - 1);
        let r = FOES;
        c.button(
            r,
            &format!("Enemy turns: {}", pace::SPEEDS[now].0),
            Action::Adjust(Adjust::Foes((now + 1) % pace::SPEEDS.len())),
            now > 0,
        );
        c.tooltip(
            r,
            "Enemy turns",
            vec![
                "How fast foes move and strike.".into(),
                "Your own figures and the time for your answer stay as they are.".into(),
                "Click for the next choice.".into(),
            ],
        );
    }
}

#[cfg(test)]
mod tests;
