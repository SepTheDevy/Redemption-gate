//! One script sets off another: the golem's wall gives way when its trigger is pulled.
use super::*;

/// Scripts that may answer a trigger. The others belong to fights and traps, which the Gate has
/// its own rules for.
const ANSWERS: [&str; 2] = ["triggerMult", "ClassBreakable"];
/// Triggers may set off triggers, but not for ever.
const DEEPEST: u8 = 4;

/// Triggers a script has pulled while the machine was still busy with it.
#[derive(Default)]
pub(super) struct Pulls {
    waiting: Vec<i32>,
    depth: u8,
}

impl Pulls {
    pub(super) fn add(&mut self, thing: i32) {
        self.waiting.push(thing);
    }
}

impl Gate {
    /// Lets the pulled triggers answer, now that the script before them has had its say.
    pub(super) fn answer_triggers(&mut self, h: &Handle, mode: Mode) {
        let pulls = &mut self.story.originals.pulls;
        let waiting = std::mem::take(&mut pulls.waiting);
        if waiting.is_empty() || pulls.depth >= DEEPEST {
            return;
        }
        pulls.depth += 1;
        for thing in waiting {
            self.pull(h, mode, thing);
        }
        self.story.originals.pulls.depth -= 1;
    }

    fn pull(&mut self, h: &Handle, mode: Mode, thing: i32) {
        let Some(key) = h.run(|r, _| r.index_of(thing)).flatten() else {
            return;
        };
        let own = &self.story.originals;
        let scripts: Vec<usize> = own
            .cast
            .iter()
            .enumerate()
            .filter(|(_, s)| s.key == key)
            .filter(|(_, s)| ANSWERS.iter().any(|a| a.eq_ignore_ascii_case(&s.class)))
            .map(|(i, _)| i)
            .collect();
        for script in scripts {
            let value = self.story.originals.value_of(script, thing);
            let mut args = [thing, 0, value].map(Value::Int).to_vec();
            args.extend([0.; 4].map(Value::Float));
            args.push(Value::Int(0));
            self.tell_script(h, script, mode, ("triggered", "(IIIFFFFI)V"), &args);
        }
    }

    /// The golem came through this wall on an earlier visit.
    pub(in crate::gate::prague::stage) fn crumble(&mut self, h: &Handle) {
        if self.campaign.journey.room != Place(21) || !self.campaign.told(707) {
            return;
        }
        let own = &self.story.originals;
        if let Some(script) = own.script_of("NQTR_11_1") {
            let wall = own.thing_of(script, "_DebrisTrigger");
            self.pull(h, Mode::Quiet, wall);
        }
    }
}
