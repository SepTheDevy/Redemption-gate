use super::*;
use Room::Place as P;
use prague::Visit::*;
impl JourneyAudit {
    pub(super) fn check_cover(&mut self, g: &Gate, h: &Handle, gun: Gun) -> Result<(), String> {
        // Audit the loaded geometry without changing a position, weapon or die.
        let mut counts = [0usize; 3];
        let shot = gun.shot(FireMode::Single);
        for i in g.team()..g.units.len() {
            let u = &g.units[i];
            if !u.alive() {
                continue;
            }
            for j in g.team()..g.units.len() {
                let v = &g.units[j];
                if j == i || !v.alive() || distance(u.at, v.at) > 12. * METRE {
                    continue;
                }
                let mut start = u.at;
                start[2] += u.kind.height() * 0.72;
                let visible = [0.18, 0.42, 0.68, 0.92]
                    .into_iter()
                    .filter(|&z| {
                        let mut end = v.at;
                        end[2] += v.kind.height() * z;
                        AiWorld::line_of_sight(h, start, end)
                            && !g.map.doors.iter().any(|d| d.hit(start, end).is_some())
                            && !g.crates.iter().any(|c| c.intersects(start, end))
                    })
                    .count();
                if g.can_hit(h, i, j, shot) != (visible > 0)
                    || g.cover(h, i, j) != ((4 - visible) as u8).min(3)
                {
                    return Err(format!("Shot crossed obstruction {} to {}", u.key, v.key));
                }
                counts[match visible {
                    0 => 0,
                    4 => 2,
                    _ => 1,
                }] += 1;
            }
        }
        // The actors may all start in the open or fully behind walls.
        // Also sample walkable points along the actual tunnel edges.
        if counts[1] == 0 {
            let height = g.hero().kind.height();
            'lanes: for u in g.units.iter().skip(g.team()).filter(|u| u.alive()) {
                for f in &g.map.faces {
                    let dist = distance(u.at, f.centre);
                    if f.locked || !(METRE..=12. * METRE).contains(&dist) {
                        continue;
                    }
                    let blocked = g.obstructions(h, u.at, u.kind.height(), f.centre, height);
                    counts[match blocked {
                        0 => 2,
                        4 => 0,
                        _ => 1,
                    }] += 1;
                    if counts[1] >= 4 {
                        break 'lanes;
                    }
                }
            }
        }
        println!(
            "{} firing lanes / blocked, partial, open {counts:?}",
            g.campaign.title()
        );
        if counts.contains(&0) {
            return Err("Missing blocked, partial or open lane in cover sample".into());
        }
        Ok(())
    }
    pub(super) fn sewers_test(
        &mut self,
        g: &mut Gate,
        h: &Handle,
        i: u8,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        let c = &g.campaign;
        let s = &c.journey.story;
        let a = &s.sewer;
        if !s.ny.samuel
            || !s.sewer_valid(i)
            || g.team() != 4
            || s.sealed(93, 103).is_none() != a.codes
            || s.sealed(94, 102).is_none() != a.chamber
            || s.sealed(93, 99).is_none() != a.device
        {
            return Err(format!("Sewer gates {i} {a:?}"));
        }
        let alt = self.alternate;
        if self.powers.enabled
            && !self.powers.verified()
            && i == 112
            && a.device
            && self.detour == 1
        {
            return self.school(g, h, input, t);
        }
        if i == 112 && matches!(g.shown_panel(), Panel::Training | Panel::Camp) {
            if g.shown_panel() == Panel::Training && !g.at_coffin() {
                return Err("Training out of reach".into());
            }
            if let Some(f) = self.frame(if g.shown_panel() == Panel::Training {
                "training"
            } else {
                "vault"
            }) {
                return Ok(Some(f));
            }
            press(input, Dik::ESCAPE, t);
            return Ok(None);
        }
        if let Some(f) = self.frame(&format!("sewer-{i}")) {
            if i == 99 {
                self.check_cover(g, h, Gun::Smg)?;
            }
            return Ok(Some(f));
        }
        let v = match i {
            93 if !a.device => Door(P(112)),
            112 if !a.device => Event(33),
            112 if !a.attached => {
                if s.quest_object()
                    .is_none_or(|(icon, _, _)| icon != "devNullTransmitterIcon")
                    || a.reward() != 50
                {
                    return Err("Missing transponder".into());
                }
                if self.detour == 0 {
                    self.detour = 1;
                    return self.mark_tunnel(g, "transponder");
                }
                Door(P(93))
            }
            93 if !a.attached && alt && self.detour == 1 => Door(P(94)),
            94 if !a.chamber && !g.note.contains("from below") => Door(P(102)),
            94 if !a.chamber => {
                self.detour = 2;
                Door(P(93))
            }
            93 if !a.attached => Door(P(99)),
            99 if !a.entered => Event(177),
            99 if a.gate == 0 => Event(if alt { 182 } else { 183 }),
            99 if self.detour < 3 => {
                self.detour = 3;
                return self.mark_tunnel(g, "floodgate");
            }
            99 if a.gate != 3 => Event(if a.gate == 1 { 182 } else { 183 }),
            99 if self.detour == 4 && alt => {
                self.detour = 5;
                Door(P(100))
            }
            99 => Door(P(100)),
            100 if !a.mural => Event(250),
            100 if self.detour == 3 && alt && !g.note.contains("Breakers reset") => Event(268),
            100 if self.detour == 3 => {
                self.detour = 4;
                return self.mark_tunnel(g, "rail");
            }
            100 if a.rail & 1 == 0 => Event(269),
            100 if a.rail & 4 == 0 => Event(270),
            100 if a.rail != 7 => Event(268),
            100 if self.detour == 4 && alt => Door(P(99)),
            100 => Door(P(101)),
            101 if !a.lake && self.detour < 6 => {
                self.detour = 6;
                return self.mark_tunnel(g, "skiff");
            }
            101 if !a.lake => Event(362),
            101 if a.far && self.detour == 6 && alt => Event(362),
            101 if !a.far => {
                self.detour = 7;
                Event(362)
            }
            101 if self.detour < 8 => {
                self.detour = 8;
                return self.mark_tunnel(g, "landing");
            }
            101 if alt && a.chamber && !self.snapshots.contains("bank") => {
                if !a.far || s.sewer_goal(i).1 != Door(P(102)) || s.toward(i, 112) != Door(P(102)) {
                    return Err("Wrong landing or compass exit on backtrack".into());
                }
                return Ok(self.frame("bank"));
            }
            101 => Door(P(102)),
            102 if !a.chamber => Event(54),
            102 if alt && self.detour == 8 && !self.snapshots.contains("bank") => Door(P(101)),
            102 if alt && self.detour == 8 => Door(P(94)),
            94 if !a.attached => {
                self.detour = 9;
                Door(P(102))
            }
            102 if !a.attached => Event(52),
            102 if self.detour < 10 => {
                if a.reward() != 10050 || s.quest_object().is_some() {
                    return Err("Device not consumed".into());
                }
                self.detour = 10;
                return self.mark_tunnel(g, "online");
            }
            102 if !g.note.contains("Tap online") => Event(52),
            102 => {
                if let Some(f) = self.frame("online") {
                    return Ok(Some(f));
                }
                self.detour = 11;
                Door(P(94))
            }
            94 => Door(P(93)),
            93 if !a.codes => Door(P(112)),
            112 if !a.codes => Event(33),
            112 if self.detour < 12 => {
                self.detour = 12;
                return self.mark_tunnel(g, "codes");
            }
            112 if !self.snapshots.contains("training") => Coffin,
            112 if !self.snapshots.contains("vault") => Event(28),
            112 => Door(P(93)),
            93 => {
                if s.quest_object()
                    .is_none_or(|(icon, _, _)| icon != "GiovanniAccessCodesIcon")
                    || a.reward() != 10200
                    || self.detour < 12
                    || !s.floor(102).defeated.contains(&50)
                    || !s.floor(101).defeated.contains(&298)
                {
                    return Err(format!(
                        "Unfinished sewer mission {a:?} {:?}",
                        s.floor(102).defeated
                    ));
                }
                if let Some(f) = self.frame("codes") {
                    return Ok(Some(f));
                }
                let kills: usize = (99..=102).map(|k| s.floor(k).defeated.len()).sum();
                println!(
                    "Phase 55 verified. Return trip {alt}, {} opponents down, {} voices, {} reloads, {} XP. {} attacks, {} retries. One tap, one reward, two routes.",
                    kills,
                    self.spoken,
                    self.restored,
                    c.xp(),
                    self.battles,
                    self.retries
                );
                g.save(false);
                self.finished = true;
                return Ok(None);
            }
            _ => return Err(format!("Sewers {i} / {} / {a:?}", self.detour)),
        };
        self.interact(g, h, v)
    }
}
