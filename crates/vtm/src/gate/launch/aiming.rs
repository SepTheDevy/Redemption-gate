//! Isolated preview tour. Use the actual floor actors, renderer, mouse hit
//! regions, and bindings even for opponents that can die before our first turn.
use super::*;

impl Check {
    // Click through an actual turn. Even the cancel/retry path has to
    // preserve every die, actor and queued action in the quicksave.
    pub(super) fn check_sword(
        &mut self,
        g: &Gate,
        input: &mut Input,
        t: u32,
        movie: bool,
    ) -> Result<Option<String>, String> {
        let (i, before, step) = self.sword_check.take().unwrap();
        let ready = g.panel == Panel::World && g.armed == Some(Attack::Strike);
        if step < 4 && before != g.turn_snapshot()? {
            return Err(format!("Preview spent a resource at mouse step {step}."));
        }
        self.redraw = true;
        let mut shot = None;
        match step {
            0 if ready => press(input, Dik::ESCAPE, t),
            1 if g.panel == Panel::World && g.armed.is_none() => {
                click_action(g, input, Action::Select(Attack::Strike), t)?;
            }
            2 if ready && g.marked_foe() == Some(i) => {
                park(g, input, (40, 31), t);
                self.shots.insert("aim-Melee".into());
                shot = Some("aim-Melee".to_string());
                if movie {
                    self.delay = 23;
                }
            }
            3 if ready && g.marked_foe() == Some(i) => {
                // Prefer the model or name plate over the initiative portrait.
                let point = g.hud.regions().find_map(|([x, y, w, h], a)| {
                    let p = (x + w / 2, y + h / 2);
                    (a == Action::Target(i) && p.1 > 110 && g.hud.hit(p) == Some(a)).then_some(p)
                });
                if let Some(p) = point {
                    let (x, y) = g.layout().virtual_point(p);
                    click(input, x.round() as i32, y.round() as i32, t);
                } else {
                    click_action(g, input, Action::Target(i), t)?;
                }
                self.steps += 1;
                self.targeted = true;
            }
            4 if g.panel == Panel::World && g.turn_snapshot()? != before => {
                self.shots.insert("sword-clicked".into());
                println!("Verified sword, cancel, sword again and one click on the enemy.");
                return Ok(None);
            }
            _ => {
                return Err(format!(
                    "Sword step {step} failed in {:?} at target {i}: {}",
                    g.panel, g.note
                ));
            }
        }
        self.sword_check = Some((i, before, step + 1));
        Ok(shot)
    }
}

#[derive(Default)]
pub(super) struct Audit {
    seen: Vec<Kind>,
    inspected: Vec<Role>,
    step: usize,
    before: Vec<u8>,
}

impl Audit {
    fn next(&self, g: &Gate) -> Option<usize> {
        g.units
            .iter()
            .position(|u| u.kind != Kind::Christof && !self.seen.contains(&u.kind))
    }
    fn sheet(&self, g: &Gate) -> Option<usize> {
        g.units
            .iter()
            .position(|u| u.kind != Kind::Christof && !self.inspected.contains(&u.role))
    }
    pub(super) fn next_floor(&self, g: &Gate) -> bool {
        self.next(g).is_none() && self.sheet(g).is_none()
    }
    pub(super) fn complete(&self) -> Result<(), String> {
        if self.inspected.len() != 14 {
            return Err(format!("Missing mine roles from {:?}", self.inspected));
        }
        println!("Inspected {} Silver Mines roles.", self.inspected.len());
        if self.seen.len() != 6 {
            return Err(format!("Missing enemy models from {:?}", self.seen));
        }
        println!(
            "Verified all seven model locations, rotation, list selection, armour and cancel with {:?}.",
            self.seen
        );
        Ok(())
    }

    pub(super) fn probe(
        &mut self,
        g: &mut Gate,
        input: &mut Input,
        t: u32,
    ) -> Result<Option<String>, String> {
        // Exercise the inspection panel for each placed variant, including
        // patrols and carriers which share the same 3D model.
        if let Some(i) = self.sheet(g) {
            let role = g.units[i].role;
            match self.step {
                0 => {
                    g.startup = false;
                    self.before = g.turn_snapshot()?;
                    g.panel = Panel::Examine(i);
                    park(g, input, (40, 31), t);
                    self.step = 1;
                    return Ok(Some(format!("sheet-{role:?}")));
                }
                1 if g.panel == Panel::Examine(i) => {
                    click_action(g, input, Action::Close, t)?;
                    self.step = 2;
                    return Ok(None);
                }
                2 if g.panel == Panel::World && self.before == g.turn_snapshot()? => {
                    self.inspected.push(role);
                    self.step = 0;
                    return Ok(None);
                }
                _ => {
                    return Err(format!(
                        "Inspection {role:?} changed a turn or stayed open at step {} in {:?}",
                        self.step, g.panel
                    ));
                }
            }
        }
        let i = self.next(g).ok_or("Missing test target")?;
        let kind = g.units[i].kind;
        let attack = match kind {
            Kind::WarGhoul | Kind::Leader => Attack::Throw,
            Kind::Szlachta | Kind::Ahzra => Attack::Shot,
            _ => Attack::Strike,
        };
        let delivery = attack.aimed().unwrap().0;
        let mut shot = None;
        let at = |zone: Location| Attack::called(delivery, zone, false);
        let selected = |g: &Gate, k| g.panel == Panel::Targeting(i, k, targeting::Origin::Planner);
        let click_part = |input: &mut Input, part| -> Result<(), String> {
            let (dx, dy) = g.dock_origin();
            let (x, y) = g
                .hud
                .views
                .body_map
                .point(part)
                .ok_or_else(|| format!("{kind:?} has no visible {part:?}"))?;
            let pos = (dx + x, dy + y);
            if g.hud.hit(pos) != Some(Action::AimPart(at(part))) {
                return Err(format!(
                    "{kind:?} {part:?} at {pos:?} maps to {:?}",
                    g.hud.hit(pos)
                ));
            }
            let (x, y) = g.layout().virtual_point(pos);
            click(input, x.round() as i32, y.round() as i32, t);
            Ok(())
        };
        let away = |g: &Gate, input: &mut Input| park(g, input, (40, 31), t);
        if self.step > 0 && self.before != g.turn_snapshot()? {
            return Err(format!(
                "{kind:?} preview changed the turn at step {}.",
                self.step
            ));
        }
        match self.step {
            0 => {
                g.startup = false;
                g.panel = Panel::Planner;
                self.before = g.turn_snapshot()?;
                if !g.aim_at(i, attack, targeting::Origin::Planner) {
                    return Err(format!("No preview for {kind:?}"));
                }
                away(g, input);
                shot = Some(format!("aim-{kind:?}"));
            }
            j @ 1..=7 if selected(g, at(Location::ALL[(j - 1) % 7])) => {
                click_part(input, Location::ALL[j % 7])?;
            }
            8 if selected(g, attack) => {
                press(input, Dik::G, t);
                away(g, input);
                if kind == Kind::Captain {
                    shot = Some("aim-gap".into());
                } else if kind == Kind::WarGhoul {
                    shot = Some("aim-plates".into());
                }
            }
            9 if selected(
                g,
                Attack::called(
                    delivery,
                    Location::Body,
                    matches!(kind, Kind::Captain | Kind::WarGhoul),
                ),
            ) =>
            {
                press(input, Dik::KEY2, t);
            }
            10 if selected(g, at(Location::Head)) => {
                press(input, Dik::G, t);
                press(input, Dik::RIGHT, t);
                shot = Some(format!("aim-turned-{kind:?}"));
            }
            11 if selected(g, at(Location::Head)) => click_part(input, Location::Heart)?,
            12 if selected(g, at(Location::Heart)) => {
                click_action(g, input, Action::AimPart(at(Location::Arm)), t)?
            }
            13 if selected(g, at(Location::Arm)) => press(input, Dik::ESCAPE, t),
            14 if g.panel == Panel::Planner => {
                println!(
                    "Checked {kind:?} {delivery:?} on floor {}.",
                    g.campaign.floor
                );
                self.seen.push(kind);
                self.step = 0;
                return Ok(None);
            }
            j => return Err(format!("{kind:?} step {j}: {:?} / {}", g.panel, g.note)),
        }
        self.step += 1;
        Ok(shot)
    }
}
