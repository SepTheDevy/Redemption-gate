use super::*;
use crate::gate::chronicle::Shem;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn north(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let n = &c.journey.story.north;
        match n.shem {
            Shem::Golem if i == 12 => return self.interact(g, h, Door(P(21))),
            Shem::Golem if !n.met => return self.interact(g, h, Event(130)),
            Shem::Golem => {
                if let Some(f) = self.frame("street") {
                    return Ok(Some(f));
                }
                return self.interact(g, h, Event(132));
            }
            Shem::Ground(_) => {
                if self.restored == 0 {
                    return self.restore(g);
                }
                if let Some(f) = self.frame("shem") {
                    return Ok(Some(f));
                }
                return self.interact(g, h, Event(132));
            }
            Shem::Carried if i == 21 && self.detour == 0 => {
                if n.blessing || !n.met || c.journey.story.floor(21).defeated != [132] {
                    return Err("Shem custody".into());
                }
                self.detour = 1;
                self.restored = 1;
                g.snapshot()
                    .save(&g.saves.as_ref().unwrap().join("shem.json"))?;
                return self.restore(g);
            }
            Shem::Carried if !self.alternate && !n.blessing => {
                return self.interact(g, h, Event(130));
            }
            Shem::Carried if i == 21 => return self.interact(g, h, Door(P(12))),
            Shem::Carried => return self.interact(g, h, c.journey.story.destination(i)),
            Shem::Garinol => {
                if n.blessing == self.alternate
                    || i != 18
                    || n.reward() != if self.alternate { 575 } else { 675 }
                {
                    return Err("Shem payout".into());
                }
                if self.restored == 2 {
                    let saved = Campaign::read(&g.saves.as_ref().unwrap().join("autosave.json"))?;
                    if saved.journey.story.north != c.journey.story.north
                        || !saved.party.has(Person::Serena)
                    {
                        return Err("Lost the new member on arrival".into());
                    }
                    // The followers may have stepped closer since the arrival autosave.
                    g.save(false);
                    return self.restore(g);
                }
                if self.detour == 1 {
                    self.detour = 2;
                    return self.interact(g, h, Event(53));
                }
                if let Some(f) = self.frame("hill") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 35 verified. {} voices, {} XP. Mendel blessing {}. One shem, Garinol and repeat.",
                    self.spoken,
                    c.xp(),
                    n.blessing
                );
                self.finished = true;
            }
        }
        Ok(None)
    }
}
