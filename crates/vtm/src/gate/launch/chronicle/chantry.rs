use super::*;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn chantry_combat(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        if matches!(g.phase, Phase::Player | Phase::React) && g.ready() {
            if let Some((saved, loading)) = self.frozen.take() {
                if loading {
                    g.verify_quick_restore(&g.saves.as_ref().unwrap().join("quick.json"))?;
                    if g.turn_snapshot()? != saved {
                        return Err(format!("Spell state drift / {}", g.note));
                    }
                    self.gate = true;
                } else {
                    g.settle_saves();
                    if g.note != "Quicksave written." {
                        return Err(format!("Spell save / {}", g.note));
                    }
                    self.frozen = Some((saved, true));
                    keypress(g, input, Bind::QuickLoad, t);
                }
                return Ok(None);
            }
            if !self.gate
                && g.units
                    .iter()
                    .any(|u| u.condition.earth > 0 && u.alive() && u.engaged)
            {
                self.frozen = Some((to_be_saved(g)?, false));
                keypress(g, input, Bind::QuickSave, t);
                return Ok(self.frame("earth"));
            }
            if g.team() == 4 {
                if g.order.iter().filter(|&&i| i < 4).count() != 4 {
                    return Err("Missing fourth initiative".into());
                }
                if let Some(f) = self.frame("initiative4") {
                    h.camera_do(|cam| {
                        println!(
                            "Four turn frame {:?} to {:?} goal {}",
                            cam.eye(),
                            g.hero().at,
                            cam.follow().goal
                        )
                    });
                    return Ok(Some(f));
                }
                if g.campaign.party.lead == Person::Erik
                    && g.phase == Phase::Player
                    && !g.campaign.vitae().unwrap().feral
                    && g.usable(Action::Blood(vitae::Power::Feral))
                {
                    g.act(h, Action::Blood(vitae::Power::Feral));
                    return Ok(None);
                }
            }
        }
        self.fight(g, input, t, h)
    }

    pub(super) fn chantry(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let a = &s.chantry;
        if !s.tunnels.reported || g.team() != 3 + usize::from(a.erik) {
            return Err("Lost party or permission.".into());
        }
        if a.erik {
            let n = c.party.index(Person::Erik).ok_or("Erik missing")?;
            if c.sheet(n).bag.count(Item::Hammer) != 1
                || g.units[n].f.fortitude != 2
                || c.sheet(n).vitae().unwrap().limits() != (20, 4)
            {
                return Err("Erik kit or blood drift".into());
            }
        }
        match i {
            32 if !self.snapshots.contains("chantry") => return Ok(self.frame("chantry")),
            33 if !a.prisoners && !self.alternate => return self.interact(g, h, Event(217)),
            34 if !a.erik && s.floor(34).defeated.contains(&34) && self.detour == 0 => {
                self.detour = 1;
                return self.mark_tunnel(g, "guardian");
            }
            34 if !a.erik && self.detour == 1 => {
                if let Some(f) = self.frame("ward") {
                    return Ok(Some(f));
                }
            }
            34 if a.erik && self.detour <= 1 => {
                self.detour = 2;
                return self.mark_tunnel(g, "erik");
            }
            34 if a.erik && self.detour == 2 => {
                if c.party.lead != Person::Erik {
                    g.act(h, Action::Focus(Person::Erik));
                    return Ok(None);
                }
                if !c.vitae().unwrap().feral {
                    g.act(h, Action::Blood(vitae::Power::Feral));
                    return Ok(None);
                }
                if g.hero().f.weapon != Weapon::Feral
                    || Attack::Strike.damage_type(g.hero().f)
                        != vtm_game::rpg::dark_ages::Damage::Aggravated
                {
                    return Err("Erik failed to shift".into());
                }
                self.detour = 3;
                return self.mark_tunnel(g, "feral");
            }
            34 if a.erik && self.detour == 3 => {
                let n = c.party.index(Person::Erik).unwrap();
                if !c.sheet(n).vitae().unwrap().feral {
                    return Err("Lost Protean on reload.".into());
                }
                self.detour = 4;
                return Ok(self.frame("erik"));
            }
            35 => {
                if c.sheet(c.party.index(Person::Erik).unwrap())
                    .vitae()
                    .unwrap()
                    .feral
                {
                    return Err("Feral Weapons lasted past scene change.".into());
                }
                if let Some(f) = self.frame("sanctum") {
                    h.camera_do(|cam| {
                        println!(
                            "Sanctum frame {:?} to {:?} goal {}",
                            cam.eye(),
                            g.hero().at,
                            cam.follow().goal
                        )
                    });
                    return Ok(Some(f));
                }
            }
            6 if a.done => {
                if self.detour < 5 {
                    self.detour = 5;
                    return self.mark_tunnel(g, "return");
                }
                if !a.challenged
                    || !a.erik
                    || a.prisoners == self.alternate
                    || !self.gate
                    || !self.snapshots.contains("initiative4")
                    || s.destination(6) != Mentor
                {
                    return Err(format!(
                        "Chantry drift {a:?}, spell {}, four actors {}",
                        self.gate,
                        self.snapshots.contains("initiative4")
                    ));
                }
                if let Some(f) = self.frame("university") {
                    return Ok(Some(f));
                }
                println!(
                    "Phase 38 verified. {} voices, {} XP. Prisoners {}, {} restores. Guardian, Erik, Protean, Earth and four turns.",
                    self.spoken,
                    c.xp(),
                    a.prisoners,
                    self.restored
                );
                self.finished = true;
                return Ok(None);
            }
            _ => (),
        }
        self.interact(g, h, s.destination(i))
    }
}
