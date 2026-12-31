use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn ready_castle(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        input: &mut Input,
        t: u32,
    ) -> Result<bool, String> {
        let c = &g.campaign;
        if self.alternate && !self.gate && c.journey.room == P(64) {
            self.interact(g, h, Door(P(65)))?;
            return Ok(true);
        }
        if c.journey.room == P(65) {
            if g.shown_panel() == Panel::Training {
                if !g.at_coffin() {
                    return Err("Training away from the haven".into());
                }
                let lead = c.party.lead;
                if let Some(i) = [0, 3].into_iter().find(|&k| !c.training[k]) {
                    // The window needs a few paints before it has its buttons.
                    let asked = format!("tuition-{lead:?}-{i}");
                    if self.snapshots.contains(&asked) {
                        return Err(format!("Castle tuition {lead:?} {i} / {}", g.note));
                    }
                    match click_action(g, input, Action::Train(i), t) {
                        Ok(()) => {
                            self.snapshots.insert(asked);
                            self.detour = 0;
                        }
                        Err(_) if self.detour < 120 => self.detour += 1,
                        Err(why) => {
                            return Err(format!(
                                "{why}. {lead:?} has {} of {} XP left, at a coffin {}, shown {:?}",
                                c.available_xp(),
                                c.xp(),
                                g.at_coffin(),
                                g.shown_panel()
                            ));
                        }
                    }
                } else {
                    press(input, Dik::ESCAPE, t);
                }
            } else if !c.training[0] || !c.training[3] {
                self.interact(g, h, Coffin)?;
            } else if let Some(u) = c
                .party
                .others
                .iter()
                .find(|u| !u.training[0] || !u.training[3])
            {
                g.act(h, Action::Focus(u.person));
            } else {
                self.gate = true;
                self.interact(g, h, Door(P(64)))?;
            }
            return Ok(true);
        }
        Ok(Self::draw_weapons(g, h))
    }
    pub(super) fn draw_weapons(g: &mut Gate, h: &Handle) -> bool {
        let c = &g.campaign;
        if c.bag.sheathed && g.can_plan(Plan::Sheathe) {
            g.act(h, Action::Plan(Plan::Sheathe));
            return true;
        }
        if let Some(u) = c.party.others.iter().find(|u| u.bag.sheathed) {
            g.act(h, Action::Focus(u.person));
            return true;
        }
        false
    }

    pub(super) fn castle_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let a = &s.castle;
        if !s.council
            || !s.castle_valid(i)
            || g.team() != 3
            || s.sealed(73, 74).is_none() != s.vozhd_down()
            || c.party.has(Person::Erik)
            || !c.party.has(Person::Wilhem)
            || !c.party.has(Person::Serena)
        {
            return Err(format!("Castle progress {i} {a:?}"));
        }
        let v = match i {
            64 => Door(P(70)),
            70 if !a.mob => Event(17),
            70 => {
                if let Some(f) = self.frame("mountain") {
                    return Ok(Some(f));
                }
                Door(P(71))
            }
            71 if self.alternate && !a.guards => Event(202),
            71 if self.alternate && !s.floor(71).opened.contains(&212) => Event(212),
            71 => {
                if self.detour < 1 {
                    self.detour = 1;
                    return self.mark_tunnel(g, "castle");
                }
                Door(P(72))
            }
            72 if self.alternate && !a.tome => Event(190),
            72 => {
                if self.detour < 2 {
                    self.detour = 2;
                    return self.mark_tunnel(g, "keep");
                }
                if let Some(f) = self.frame("keep") {
                    return Ok(Some(f));
                }
                Door(P(73))
            }
            73 if !a.door => {
                if self.detour < 3 {
                    self.detour = 3;
                    return self.mark_tunnel(g, "vault");
                }
                Event(104)
            }
            73 if !s.vozhd_down() => {
                if self.detour < 4 {
                    self.detour = 4;
                    return self.mark_tunnel(g, "vozhd");
                }
                if let Some(f) = self.frame("opened") {
                    return Ok(Some(f));
                }
                self.routes += 1;
                g.follow_objective(h);
                return Ok(None);
            }
            73 => {
                if self.detour < 5 {
                    self.detour = 5;
                    return self.mark_tunnel(g, "after-boss");
                }
                Door(P(74))
            }
            74 if !a.fallen => {
                if self.detour < 6 {
                    self.detour = 6;
                    return self.mark_tunnel(g, "before-collapse");
                }
                if let Some(f) = self.frame("vault") {
                    return Ok(Some(f));
                }
                Event(45)
            }
            74 => {
                let old = Campaign::read(&g.saves.as_ref().unwrap().join("before-collapse.json"))?;
                // The walk from the checkpoint to the trigger moves all three actors.
                // It can also run out the three seconds that follow a spent blood point.
                let mut expected = old.clone();
                let mut now = g.snapshot();
                expected.journey.story.castle.fallen = true;
                expected.at = now.at;
                Self::discovered(g, &mut expected, &now);
                // The scripts of the original note what they have shown.
                let marks = &now.journey.story.marks;
                if marks.is_superset(&expected.journey.story.marks) {
                    expected.journey.story.marks.clone_from(marks);
                }
                for (saved, arrived) in expected.party.others.iter_mut().zip(&now.party.others) {
                    saved.at = arrived.at;
                }
                for side in [&mut expected, &mut now] {
                    let others = side.party.others.iter_mut();
                    let others = others.filter_map(|m| m.vitality.as_mut());
                    side.journey
                        .vitae
                        .iter_mut()
                        .chain(others)
                        .for_each(|v| v.next_turn());
                }
                if now != expected
                    || c.source_xp() != old.source_xp() + 355
                    || self.alternate && (!a.guards || !a.tome)
                {
                    let a = serde_json::to_value(&expected).map_err(|e| e.to_string())?;
                    let b = serde_json::to_value(&now).map_err(|e| e.to_string())?;
                    return Err(format!(
                        "Collapse changed {}. XP {}/{}",
                        differs(&a, Some(&b)),
                        c.source_xp(),
                        old.source_xp() + 355
                    ));
                }
                if self.detour < 7 {
                    self.detour = 7;
                    return self.mark_tunnel(g, "fall");
                }
                println!(
                    "Phase 46 verified. {} voices, {} XP, {} restores, {} routes, {} retries. {} of 82 enemies defeated. Guards {}. Tome {}. Three present at collapse.",
                    self.spoken,
                    c.xp(),
                    self.restored,
                    self.routes,
                    self.retries,
                    (71..=73).map(|k| s.floor(k).defeated.len()).sum::<usize>(),
                    a.guards,
                    a.tome
                );
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Unexpected room {i}")),
        };
        self.interact(g, h, v)
    }
}
