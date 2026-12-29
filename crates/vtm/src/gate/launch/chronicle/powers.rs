//! Run inside the existing disposable chapter replay. No actor, rank,
//! blood, inventory, round or target is injected into the encounter.
use super::*;
use vitae::Power;

#[derive(Default)]
pub(in crate::gate::launch) struct Practice {
    pub(in crate::gate::launch) enabled: bool,
    stage: u8,
    start: u8,
    awe_tick: u32,
    count: u8,
    round: u32,
    saved: Vec<u8>,
}
impl Practice {
    pub(in crate::gate::launch) fn verified(&self) -> bool {
        self.stage == 8
    }
    // None hands control back to the ordinary campaign player.
    pub(super) fn play(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<Option<String>>, String> {
        if t < 3
            || self.verified()
            || !g.ready()
            || g.shown_panel() != Panel::World
            || g.phase != Phase::Player
            || g.campaign.party.lead != Person::Christof
            || g.hero().acted
        {
            return Ok(None);
        }
        let Some(v) = g.campaign.vitae() else {
            return Ok(None);
        };
        let p = &g.hero().condition.powers;
        if self.stage == 3 && !p.late && g.round != self.round {
            // A group killed outright never gets to the late pass.
            self.stage = 0;
        }
        let shot = match self.stage {
            0 if v.pool >= 2
                && g.usable(Action::Blood(Power::Potence))
                && g.usable(Action::Blood(Power::Celerity)) =>
            {
                self.start = v.pool;
                self.count = v.celerity.min(2).min(v.pool - 1);
                self.round = g.round;
                self.stage = 1;
                Some("discipline-before".into())
            }
            1 => {
                click_action(g, input, Action::Blood(Power::Potence), t)?;
                self.stage = 2;
                None
            }
            2 => {
                if !p.potence || v.pool + p.speed + 1 != self.start {
                    return Err(format!("Potence click or blood cost failed. {}", g.note));
                }
                if p.speed < self.count {
                    click_action(g, input, Action::Blood(Power::Celerity), t)?;
                    self.stage = 3;
                    None
                } else {
                    return Err("Already spent all dots".into());
                }
            }
            3 if p.speed == 0 || !p.late && p.speed != p.pending => {
                return Err(format!("Celerity click failed. {}", g.note));
            }
            3 if p.speed < self.count => {
                self.stage = 2;
                None
            }
            3 if p.late => {
                if g.round != self.round
                    || g.rules.extra.is_some()
                    || g.usable(Action::Blood(Power::Celerity))
                    || !p.potence
                    || !g.action_free()
                {
                    return Err("Late action out of order or repeatable".into());
                }
                self.saved = to_be_saved(g)?;
                keypress(g, input, Bind::QuickSave, t);
                self.stage = 4;
                Some("discipline-late".into())
            }
            4 => {
                g.settle_saves();
                if g.note != "Quicksave written." {
                    return Err(format!("Cannot save late action. {}", g.note));
                }
                keypress(g, input, Bind::QuickLoad, t);
                self.stage = 5;
                None
            }
            5 => {
                g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
                if !p.late || self.saved != g.turn_snapshot()? {
                    return Err("Late action changed on reload".into());
                }
                self.stage = 6;
                println!(
                    "Restored round {}, Potence {}, Celerity {} of {}, {} blood remaining via hotbar and quicksave.",
                    g.round,
                    g.profile(HERO).automatic_strength(),
                    p.speed - p.pending,
                    p.speed,
                    v.pool
                );
                Some("discipline-loaded".into())
            }
            6 if !p.late
                && g.focus_foe()
                    .is_some_and(|k| g.range(k) < 10. * METRE && g.units[k].has_mind())
                && g.usable(Action::Blood(Power::Art(discipline::Art::Awe))) =>
            {
                self.start = v.pool;
                click_action(g, input, Action::Blood(Power::Art(discipline::Art::Awe)), t)?;
                self.stage = 7;
                self.awe_tick = t;
                None
            }
            // Let the effect land in the replay before the scripted player
            // moves the camera to its next attack. No delay in normal play.
            7 if t.saturating_sub(self.awe_tick) < 9 => None,
            7 => {
                if !p.magic.awed || self.start != v.pool + 1 || !g.action_free() {
                    return Err(format!(
                        "Awe did not cost one blood and leave an action. {}",
                        g.note
                    ));
                }
                println!(
                    "Christof used Awe. {}. {} blood. Action unspent.",
                    g.note, v.pool
                );
                self.stage = 8;
                Some("discipline-awe".into())
            }
            _ => return Ok(None),
        };
        Ok(Some(shot))
    }
}

impl JourneyAudit {
    /// Walk up to the sarcophagus as Samuel and buy a dot with his own
    /// earnings. Then use the learned power through the normal hotbar.
    pub(super) fn school(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        use Action::*;
        use Person::*;
        let c = &g.campaign;
        let sam = c.party.lead == Samuel;
        let rank = c.secrecy();
        let art = Blood(Power::Unseen);
        let stage = &mut self.powers.stage;
        let (button, label) = match *stage {
            0 => (Focus(Samuel), Some("school-party")),
            1 if sam && rank == 1 => {
                if g.shown_panel() != Panel::Training {
                    return self.interact(g, h, prague::Visit::Coffin);
                }
                (StudyPage(true), Some("school-start"))
            }
            2 if g.at_coffin() && g.hud.study_powers && c.spent_xp() == 0 => {
                (Train(training::OBFUSCATE), Some("school-before"))
            }
            3 if sam && rank == 2 && c.spent_xp() == 50 && g.at_coffin() => {
                (Close, Some("school-after"))
            }
            4 if sam && g.shown_panel() == Panel::World && g.usable(art) => {
                (art, Some("school-learned"))
            }
            5 if g.in_shadow() => (art, Some("school-hidden")),
            6 if sam && !g.in_shadow() => (Focus(Christof), None),
            7 if c.party.lead == Christof && !g.in_shadow() && !g.usable(art) => {
                println!(
                    "Samuel bought Unseen Presence for 50 XP, entered and left concealment, then handed control back to Christof."
                );
                *stage = 8;
                return Ok(None);
            }
            _ => {
                return Err(format!(
                    "Haven stage {stage}, {:?}, rank {rank}, {:?}, {}",
                    c.party.lead,
                    g.shown_panel(),
                    g.note
                ));
            }
        };
        if let Some(label) = label
            && let Some(f) = self.frame(label)
        {
            return Ok(Some(f));
        }
        click_action(g, input, button, t)?;
        self.powers.stage += 1;
        Ok(None)
    }
}
