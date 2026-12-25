//! Spend real expedition rewards through the character sheet and check that
//! training survives equipment changes, defeated-actor saves and stairs.
use super::*;

#[derive(Default)]
pub(super) struct Lessons {
    bought: usize,
    step: u8,
    xp: u32,
    before: u8,
    after: u8,
}

impl Lessons {
    pub(super) fn ready(&self, g: &Gate) -> bool {
        self.step != 0
            || (self.bought < 2
                && g.panel == Panel::World
                && g.phase == Phase::Explore
                && g.ready()
                && g.action_free()
                && !g.hero().engaged
                && g.campaign.available_xp() >= if self.bought == 0 { 40 } else { 60 })
    }

    pub(super) fn probe(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let first = self.bought == 0;
        let (lesson, price, name) = if first {
            (1, 40, "archery")
        } else {
            (0, 60, "melee")
        };
        let stat = if first {
            g.hero().f.archery
        } else {
            g.hero().f.skill
        };
        let shot = |label: &str| Some(format!("{label}-{name}"));
        let away = |input: &mut Input| park(g, input, (40, 31), t);
        let mut capture = None;
        match self.step {
            0 => {
                self.xp = c.available_xp();
                self.before = stat;
                keypress(g, input, Bind::Sheet, t);
                away(input);
                capture = shot("character");
            }
            1 if g.panel == Panel::Sheet => {
                click_action(g, input, Action::Open(Panel::Training), t)?;
                capture = shot("training");
            }
            2 if g.panel == Panel::Training => {
                // Melee is too expensive the first time, Archery already
                // learned the second. Neither attempt may cost an action.
                let locked = 1 - lesson;
                if g.hud.regions().any(|(_, a)| a == Action::Train(locked)) {
                    return Err(format!(
                        "Unexpected training action {locked} at {} XP.",
                        self.xp
                    ));
                }
                let (dx, dy) = g.layout().center();
                let [x, y, w, h] = training::button(locked, 70);
                let (x, y) = g.layout().virtual_point((x + w / 2 + dx, y + h / 2 + dy));
                click(input, x.round() as i32, y.round() as i32, t);
            }
            3 if g.panel == Panel::Training
                && self.xp == c.available_xp()
                && !c.training[lesson] =>
            {
                click_action(g, input, Action::Train(lesson), t)?;
            }
            4 if g.panel == Panel::Training
                && c.training[lesson]
                && stat == self.before + 1
                && c.available_xp() + price == self.xp =>
            {
                let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                if saved != g.snapshot() || saved != g.checkpoint {
                    return Err(format!("Training {name} was not saved exactly."));
                }
                println!(
                    "Verified {name} from {} to {stat} for {price} XP, {} earned, {} remaining, on floor {}.",
                    self.before,
                    c.xp(),
                    c.available_xp(),
                    c.floor
                );
                self.after = c.floor;
                away(input);
                capture = shot("trained");
            }
            5 if g.panel == Panel::Training => {
                click_action(g, input, Action::Open(Panel::Sheet), t)?;
            }
            6 if g.panel == Panel::Sheet => {
                press(input, Dik::ESCAPE, t);
                self.bought += 1;
                self.step = 0;
                return Ok(None);
            }
            step => {
                return Err(format!(
                    "Training {name} step {step}, {:?}, {} XP. {}",
                    g.panel,
                    c.available_xp(),
                    g.note
                ));
            }
        }
        self.step += 1;
        Ok(capture)
    }
    pub(super) fn complete(&self, g: &Gate) -> Result<(), String> {
        let c = &g.campaign;
        if self.bought != 2
            || self.after >= c.floor
            || c.training != [true, true, false, false]
            || c.available_xp() + 100 != c.xp()
        {
            return Err("Missing XP, trained dots or stairs after training.".into());
        }
        let base = c.bag.fighter(g.hero().f.wounds, c.infected);
        if g.hero().f.archery != base.archery + 1 || g.hero().f.skill != base.skill + 1 {
            return Err("Training and worn bonuses do not match after travel.".into());
        }
        println!(
            "Verified both permanent dots on floor {} after spending 100 XP.",
            c.floor
        );
        Ok(())
    }
}
