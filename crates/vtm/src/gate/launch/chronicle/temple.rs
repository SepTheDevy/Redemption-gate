use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn temple_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let t = &s.temple;
        if !s.temple_valid(i)
            || g.team() != 2 + usize::from(t.lily)
            || !s.london.pink
            || s.sealed(85, 86).is_none() != t.passage
            || s.sealed(79, 92).is_none()
        {
            return Err(format!("Temple state {i} {t:?}"));
        }
        if let Some(frame) = self.frame(&format!("temple-{i}")) {
            return Ok(Some(frame));
        }
        if (86..=89).contains(&i) && !t.heart && !g.rules.sneaking && g.can_plan(Plan::Hide) {
            g.act(h, Action::Plan(Plan::Hide));
            return Ok(None);
        }
        let v = match i {
            79 if self.detour == 0 => Door(P(85)),
            85 if !t.proposition => Event(97),
            85 if !t.lily => Event(108),
            85 if self.detour == 0 => {
                let lily = c.sheet(c.party.index(Person::Lily).unwrap());
                if t.meeting != Some(if self.alternate { 2 } else { 0 })
                    || lily.bag.count(Item::Dagger) != 2
                    || !lily.bag.worn(Item::Bracelet)
                    || lily.vitae().unwrap().generation != 9
                {
                    return Err(format!("Lily joined incorrectly {t:?}"));
                }
                self.detour = 1;
                return self.mark_tunnel(g, "lily");
            }
            85 if !t.passage => Event(19),
            85 if self.detour == 1 => {
                self.detour = 2;
                return self.mark_tunnel(g, "passage");
            }
            85 => Door(P(86)),
            86..=89 if self.detour < i - 83 => {
                self.detour = i - 83;
                return self.mark_tunnel(g, &format!("floor-{i}"));
            }
            86 if !t.worship => {
                self.routes += 1;
                g.act(h, Action::Move([-471., -1164., 0.]));
                return Ok(None);
            }
            86 if !s.floor(86).opened.contains(&234) => Event(234),
            86 if !s.floor(86).opened.contains(&278) => Event(278),
            86 => Door(P(87)),
            87 if !t.switches.contains(&(87, 362)) => Event(362),
            87 if !t.warning => {
                self.routes += 1;
                g.act(h, Action::Move([361., 2456., -736.]));
                return Ok(None);
            }
            87 => Door(P(88)),
            88 => Door(P(89)),
            89 if !t.met => Event(174),
            89 if !t.heart => {
                let j = g
                    .units
                    .iter()
                    .position(|u| u.key == 176 && u.alive())
                    .ok_or("Lucretia did not return")?;
                self.routes += 1;
                if !g.alert(h, Some(j)) {
                    g.act(h, Action::Move([2977., 1448., -704.]));
                }
                return Ok(None);
            }
            89 if self.detour < 7 => {
                self.detour = 7;
                return self.mark_tunnel(g, "heart-lead");
            }
            89 => {
                if !t.worship
                    || !t.warning
                    || t.peace != self.alternate
                    || !s.floor(89).defeated.contains(&176)
                    || t.reward() != if self.alternate { 5150 } else { 5050 }
                    || self.restored < 7
                {
                    return Err(format!("Temple ending {t:?}"));
                }
                if let Some(frame) = self.frame("sanctum") {
                    return Ok(Some(frame));
                }
                println!(
                    "Phase 51 verified. {} voices, {} reloads, {} XP. {} attacks, {} retries, {} defeated. Resistance tried {}. Humanity {}. {:?}",
                    self.spoken,
                    self.restored,
                    c.xp(),
                    self.battles,
                    self.retries,
                    (86..=89).map(|k| s.floor(k).defeated.len()).sum::<usize>(),
                    self.gate,
                    c.sheet(c.party.index(Person::Christof).unwrap())
                        .vitae()
                        .unwrap()
                        .humanity,
                    t
                );
                g.save(false);
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Unexpected room {i}")),
        };
        self.interact(g, h, v)
    }
}
